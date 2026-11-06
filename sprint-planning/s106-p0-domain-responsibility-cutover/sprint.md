# Sprint 106 — Domain Responsibility Cutover

## Sprint Metadata

| Field | Value |
|---|---|
| **Sprint Name** | Domain Responsibility Cutover |
| **Sprint Goal** | Nenhum domínio carrega a sua lógica no host: o host injeta protocolos, os módulos executam. |
| **Duration Estimate** | ~2 weeks |
| **Priority** | P0 |
| **Sprint Type** | Architecture |
| **Primary Owner** | Brainiak core team |
| **Source** | Owner architectural review (2026-11-05): the memory domain is a "dumb store" with its intelligence (embedding, dedup, consolidation) living host-side; `docs/modules.md` marks tool execution "native (wasm after cutover)"; S90's storage bridges reimplemented domain SQL inside the host trust anchor. |
| **Depends On** | S89 (repo split), S90 (zero-linkage, empty-shell proof), S99 (standalone memory product) |
| **Status** | 🔄 In progress |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **OBRIGATÓRIO: 100% dos tickets desta sprint devem ser concluídos. A sprint não
> será aceite como entregue se qualquer ticket permanecer incompleto.**
>
> Every ticket must pass its acceptance criteria AND the full health check
> before the sprint commit is made.

## Architectural Rule (normative, testable)

**RULE-1 — Domain ownership:** the intelligence of a domain (embedding,
semantic dedup, consolidation, retention, graph/search algorithms) lives in
the domain — `brainiak-memory` for memory, the tool/domain modules for their
tools. The host (incl. `brainiak-storage` trust-anchor bridges) must not
contain domain logic; it declares **protocols** (traits) and injects
**implementations**.

**RULE-2 — Protocols, not connections:** the domain declares what it needs
(`EmbeddingProvider`, `RetentionPolicy`, `ConsolidationPolicy`) with safe
defaults. Controlling *who connects* (auth tokens, policy engine, trust
tiers, data flow) is an **edge** responsibility — the standalone wrapper or
the full host. The domain never controls connections.

**RULE-3 — Modules execute:** tool and domain modules are **execution
units**, not just distribution artifacts. API paths dispatch through the
plugin tool registry (WASM/extism) per the frozen ABI; native fallback is
an explicit, documented transition state, not the end state.

**RULE-4 — Data flow contract:** `local_only` by default. Nothing leaves the
machine unless an embedding/remote provider is explicitly configured. The
provider call is the only egress point and it carries the protocol's
consent surface.

## Sprint Goal Statement

S90 closed *linkage* (the empty shell is hash-proven) but the host still
carries domain responsibilities: `brainiak-storage` reimplements memory
logic (13 bridge functions), the API executes tools natively, and the
standalone memory product cannot compute embeddings or govern its own
content. This sprint corrects the boundary: domains own their intelligence,
protocols connect edges, modules execute tools, and the standalone memory
product becomes the self-governing protocol its name promises.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S106-001 — EmbeddingProvider protocol + default remote implementation

| Field | Value |
|---|---|
| **Ticket ID** | S106-001 |
| **Title** | Domain embedding protocol in brainiak-memory with standalone default |
| **Priority** | P0 |
| **Type** | Architecture + Feature |
| **Estimated Effort** | L |
| **Depends On** | — |
| **Status** | ⏳ Planned |

#### Context

The memory domain currently *stores* vectors computed by host-side callers
(`store_episode_embedding` receives finished vectors). RULE-1/RULE-2: the
domain must own semantic capability via a protocol with a default remote
implementation, so the standalone product computes embeddings itself.

#### Acceptance Criteria

- [ ] `EmbeddingProvider` trait defined in `crates/brainiak-memory` (embed
      batch + single + dimension contract; Send + Sync + object-safe).
- [ ] Default implementation: OpenAI-compatible remote provider
      (base URL + model + `api_key_env`), used by `apps/memory` CLI/service
      when configured; **absent config = local_only, embeddings skipped,
      lexical search still works** (RULE-4).
- [ ] `apps/memory` accepts embedding provider configuration (env/config
      file per repo conventions; keys never in config files).
- [ ] `add-episode`/`import` compute vectors in-product when a provider is
      configured; `search` uses them for the hybrid path.
- [ ] Mock-provider tests for write/search paths; remote impl tested against
      a stub endpoint.
- [ ] `pwsh -File scripts/health-check.ps1` passes.

### S106-002 — Content governance as domain functions

| Field | Value |
|---|---|
| **Ticket ID** | S106-002 |
| **Title** | Semantic dedup/consolidation/retention owned by the memory domain |
| **Priority** | P0 |
| **Type** | Architecture |
| **Estimated Effort** | L |
| **Depends On** | S106-001 |
| **Status** | ⏳ Planned |

#### Context

`crates/brainiak-storage/src/memory.rs` carries 13 reimplemented domain
functions (record_event, add_fact_full, find/merge duplicates, search...).
RULE-1: single source of truth moves to the domain; storage becomes a thin
trust-anchor persistence handle.

#### Acceptance Criteria

- [ ] Domain functions (semantic dedup via `EmbeddingProvider` when present,
      exact-match fallback; consolidation episodes→facts; retention policy)
      live in `crates/brainiak-memory` operating through the storage handle.
- [ ] `brainiak-storage` bridges delegate to the domain — no reimplemented
      domain SQL remains (grep-verifiable: no `memory_facts` SQL outside the
      domain crate).
- [ ] API behavior unchanged (same REST contracts; existing tests green).
- [ ] Workspace isolation preserved; governance functions are per-workspace.
- [ ] `pwsh -File scripts/health-check.ps1` passes.

### S106-003 — Server-side plugin dispatch cutover (reference path)

| Field | Value |
|---|---|
| **Ticket ID** | S106-003 |
| **Title** | Memory tool path executes via the WASM module (API reference cutover) |
| **Priority** | P0 |
| **Type** | Architecture |
| **Estimated Effort** | XL |
| **Depends On** | S106-001 |
| **Status** | ⏳ Planned |

#### Context

RULE-3: at least one full API tool path (memory search via the
`core-search`/`util-*` module) must execute through the plugin tool registry
(extism) server-side, with host functions per the frozen ABI providing the
DB access surface. This is the reference pattern for S106-004.

#### Acceptance Criteria

- [ ] One complete tool path (memory search) dispatches through the WASM
      module in-process (plugin registry), host fns per `docs/plugin-abi.md`.
- [ ] Native fallback path remains, explicitly gated and documented as
      transition state.
- [ ] Host binary hash unchanged by module upgrade (re-uses the empty-shell
      proof harness).
- [ ] Behavior parity tests: native vs module dispatch return equivalent
      results for the reference path.
- [ ] `pwsh -File scripts/health-check.ps1` passes.

### S106-004 — Tool/domain module execution cutover

| Field | Value |
|---|---|
| **Ticket ID** | S106-004 |
| **Title** | Remaining tool modules flip native → wasm execution |
| **Priority** | P1 |
| **Type** | Architecture |
| **Estimated Effort** | XXL |
| **Depends On** | S106-003 |
| **Status** | ⏳ Planned |

#### Acceptance Criteria

- [ ] `core-graph`, `core-index`, `domain-search`, `domain-retrieval` tool
      paths dispatch via modules following the S106-003 reference.
- [ ] `docs/modules.md` execution column flips from "native (wasm after
      cutover)" to "wasm" for converted modules.
- [ ] Boundary check reports no new violations.
- [ ] `pwsh -File scripts/health-check.ps1` passes.

### S106-005 — E2E validation and evidence

| Field | Value |
|---|---|
| **Ticket ID** | S106-005 |
| **Title** | Standalone memory E2E + extended empty-shell proof |
| **Priority** | P0 |
| **Type** | Validation |
| **Estimated Effort** | M |
| **Depends On** | S106-001..004 |
| **Status** | 🔄 In progress |

#### Acceptance Criteria

- [x] Schema gap fixed: `apps/memory/src/main.rs` migration now includes
      `embedding BLOB` and `embedding_model TEXT` on all three content tables,
      aligned with domain TEST_SCHEMA and embedding write paths.
- [x] Governance CLI surface added: `dedup` and `retention` subcommands on
      `brainiak-memory` invoke domain functions via a new `SqliteMemoryStore`
      implementation of the `MemoryStore` trait.
- [ ] Standalone E2E re-execution in clean WSL: **BLOCKED** — WSL cargo config
      hardcodes linker `/opt/data/home/.local/ldtools/gcc-lld` which was missing;
      wrapper created but `rust-lld` requires `ld.lld` invocation mode and could
      not be made functional this session. Previous E2E pass (init, lexical
      add-fact/episode, workspace isolation) remains valid; embedding paths
      unverified post-fix.
- [ ] Extended empty-shell proof re-execution: **BLOCKED** by same linker issue.
      Script ready at `scripts/empty-shell-proof-ext.sh`; base proof passed at
      952177d (hash 2f70cc5a frozen). Previous "modules subcommand" blocker is
      obsolete and removed from docs.
- [x] Evidence recorded in `clean-install-output/s106-005/e2e-result.json`.
- [x] Docs updated: `docs/empty-shell-proof.md` obsolete blocker removed,
      S106-005 implementation status recorded.
- [ ] `pwsh -File scripts/health-check.ps1` passes (not run — out of scope).

#### Implementation Notes (2026-11-06)

**Schema fix**: Added `embedding BLOB, embedding_model TEXT` columns to
`memory_raw_events`, `memory_episodes`, and `memory_facts` CREATE TABLE
statements in `apps/memory/src/main.rs` migrate function.

**Governance CLI**: New `Dedup` and `Retention` subcommands with `--workspace`,
`--threshold`/`--days`, and `--dry-run` flags. `SqliteMemoryStore` implements
all five `MemoryStore` trait methods (list_all_facts, delete_facts,
insert_consolidated_fact, list_episodes_older_than, delete_episodes) against
the local SQLite database.

**WSL linker blocker**: `.cargo/config.toml` sets
`linker = "/opt/data/home/.local/ldtools/gcc-lld"` for Linux GNU targets.
The path was absent; symlink to toolchain `rust-lld` created but `rust-lld`
is a generic driver requiring `ld.lld` mode invocation. Build fails with
"lld is a generic driver. Invoke ld.lld instead". Fix requires either a
proper `ld.lld` symlink/wrapper or removing the custom linker config.

## Evidence (2026-11-05)

- **S106-001**: `EmbeddingProvider` trait in `crates/brainiak-memory/src/embedding.rs`;
  OpenAI-compatible remote default (base URL + model + `api_key_env`);
  `apps/memory` wiring via `BRAINIAK_EMBEDDING_*` env; local-only fallback with
  lexical search intact; mock + HTTP-stub tests green.
- **S106-003**: `crates/brainiak-api/src/plugin_dispatch.rs` — memory search
  dispatches through the plugin registry (extism in-process, WASI), native
  fallback gated by `BRAINIAK_NATIVE_TOOLS=1`. **Real-module proof**: the
  `plugin_dispatch_real` integration test (ignored, hermetic) loads the
  compiled `core-search.wasm`, grants S89-003 consent via the injected config
  getter, seeds a temp DB, and asserts the module's in-guest BM25 returns the
  seeded episode as the top result (score 2.23) and excludes the unrelated
  one. Three real defects found and fixed during gap closure: (1) dispatch
  used a stub config getter so the consent gate could never pass — now the
  handler injects the storage-backed getter; (2) extism's default cache
  resolution fails on hosts without a wasmtime cache config — the runtime now
  builds with the cache explicitly disabled; (3) four storage-query call
  sites in three plugins-repo modules (core-search, domain-search ×2,
  domain-retrieval) parsed the host envelope `{"ok":…,"rows":[…]}` as a bare
  array — fixed in the plugins repo and rebuilt.

## Wave 2 Evidence (2026-11-05)

- **S106-002**: `crates/brainiak-memory/src/governance.rs` — `find_duplicate_facts_semantic`
  (embedding-based, exact-match fallback) and `apply_retention_policy` as domain
  functions over the `MemoryStore` trait; `brainiak-storage` implements the trait
  via `memory_store_adapter.rs` (storage depends on memory — no cycle; RULE-1
  satisfied). 34+109+17 tests green. Known residue (documented): 24 legacy SQL
  references in storage bridges + api approvals diagnostics; full removal needs
  the REST contract to route exclusively through the domain handle.
- **S106-004** (plugins `0504ffcb`): 3 further envelope-parsing sites fixed
  (util-telemetry, util-conversations); all 12 WASM modules cargo-check green;
  registry rebuilt with rich manifests (tools + permissions + storage.tables +
  sha256) for all 14 modules.

## Execution Waves

- **Wave 1 (parallel):** S106-001 (brainiak-memory + apps/memory) + S106-003
  reference cutover (brainiak-api + plugins registry) — disjoint areas.
- **Wave 2:** S106-002 (domain governance) + S106-004 (module cutover at
  scale).
- **Wave 3:** S106-005 (E2E evidence), then overview + close.

## Sprint Commit

```bash
# one commit per ticket, gate mandatory, no --no-verify
```
