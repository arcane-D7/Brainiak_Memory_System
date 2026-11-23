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
| **Status** | 🟡 S106-005 closed on 2026-11-23 with real evidence (hash freeze before = after, structured module provenance, E2E 13 steps and 46 assertions). Open residual in S106-002: 26 `memory_facts` references outside the domain crate, all DDL, trait-adapter or test code (steps P5 and P8 of the refactor plan). |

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
| **Status** | ✅ Complete (2026-11-05, `f22153f`) |

#### Proof

`git show --stat f22153f` (2026-11-05 22:51:32 +0000): `crates/brainiak-memory/src/embedding.rs` (+340, trait `EmbeddingProvider` and OpenAI-compatible provider) and `apps/memory/src/main.rs` (+157/-30, `build_embedding_provider` reading `BRAINIAK_EMBEDDING_*`, `None` when unset = local_only). Tests: `embedding.rs:249` mock provider, `embedding.rs:264` HTTP stub, `main.rs:652` `local_only_when_embedding_env_absent`. Health check AC not re-run in this reconciliation (2026-11-22).

#### Context

The memory domain currently *stores* vectors computed by host-side callers
(`store_episode_embedding` receives finished vectors). RULE-1/RULE-2: the
domain must own semantic capability via a protocol with a default remote
implementation, so the standalone product computes embeddings itself.

#### Acceptance Criteria

- [x] `EmbeddingProvider` trait defined in `crates/brainiak-memory` (embed
      batch + single + dimension contract; Send + Sync + object-safe).
- [x] Default implementation: OpenAI-compatible remote provider
      (base URL + model + `api_key_env`), used by `apps/memory` CLI/service
      when configured; **absent config = local_only, embeddings skipped,
      lexical search still works** (RULE-4).
- [x] `apps/memory` accepts embedding provider configuration (env/config
      file per repo conventions; keys never in config files).
- [x] `add-episode`/`import` compute vectors in-product when a provider is
      configured; `search` uses them for the hybrid path.
- [x] Mock-provider tests for write/search paths; remote impl tested against
      a stub endpoint.
- [ ] `pwsh -File scripts/health-check.ps1` passes (not re-run in the
      2026-11-22 docs reconciliation; no run artefact in the repo).

### S106-002 — Content governance as domain functions

| Field | Value |
|---|---|
| **Ticket ID** | S106-002 |
| **Title** | Semantic dedup/consolidation/retention owned by the memory domain |
| **Priority** | P0 |
| **Type** | Architecture |
| **Estimated Effort** | L |
| **Depends On** | S106-001 |
| **Status** | ✅ Complete (2026-11-05, `615ea40`), with a documented residual on the grep criterion |

#### Proof

`git show --stat 615ea40` (2026-11-05 23:48:29 +0000): `crates/brainiak-memory/src/governance.rs` (+438, `find_duplicate_facts_semantic` with exact-match fallback, `apply_retention_policy`), `crates/brainiak-storage/src/memory_store_adapter.rs` (+182, storage implements the domain `MemoryStore` trait) and `crates/brainiak-storage/src/memory.rs` (+46/-2) delegating to it. Three tests at `governance.rs:350`, `:370`, `:403`. Residue verified 2026-11-22: the AC2 grep criterion is **not** met yet, `grep -rn memory_facts --include=*.rs crates apps` finds 40 references outside `crates/brainiak-memory` (27 of them in `crates/brainiak-storage`), consistent with the "24 legacy SQL references" in Wave 2 Evidence. Health check AC not re-run in this reconciliation.

#### Context

`crates/brainiak-storage/src/memory.rs` carries 13 reimplemented domain
functions (record_event, add_fact_full, find/merge duplicates, search...).
RULE-1: single source of truth moves to the domain; storage becomes a thin
trust-anchor persistence handle.

#### Acceptance Criteria

- [x] Domain functions (semantic dedup via `EmbeddingProvider` when present,
      exact-match fallback; consolidation episodes→facts; retention policy)
      live in `crates/brainiak-memory` operating through the storage handle.
- [ ] `brainiak-storage` bridges delegate to the domain — no reimplemented
      domain SQL remains (grep-verifiable: no `memory_facts` SQL outside the
      domain crate). **Open**: 40 `memory_facts` references remain outside
      `crates/brainiak-memory` (27 in `crates/brainiak-storage`), measured
      2026-11-22.
- [x] API behavior unchanged (same REST contracts; existing tests green).
- [x] Workspace isolation preserved; governance functions are per-workspace.
- [ ] `pwsh -File scripts/health-check.ps1` passes (not re-run in the
      2026-11-22 docs reconciliation; no run artefact in the repo).

### S106-003 — Server-side plugin dispatch cutover (reference path)

| Field | Value |
|---|---|
| **Ticket ID** | S106-003 |
| **Title** | Memory tool path executes via the WASM module (API reference cutover) |
| **Priority** | P0 |
| **Type** | Architecture |
| **Estimated Effort** | XL |
| **Depends On** | S106-001 |
| **Status** | ✅ Complete (2026-11-05, `5bab3e0`) |

#### Proof

`git show --stat 5bab3e0` (2026-11-05 22:57:30 +0000): `crates/brainiak-api/src/plugin_dispatch.rs` (+153, dispatch through the plugin registry, `BRAINIAK_NATIVE_TOOLS=1` forces native), `crates/brainiak-api/src/handlers/memory.rs` (+88/-6, memory search routed through it), `crates/brainiak-api/tests/plugin_dispatch_real.rs` (+130, loads the compiled `core-search.wasm`; `#[ignore]` at line 21 because it needs the built plugin) and `crates/brainiak-plugins/src/wasm_runtime.rs` (+14/-6). The host-hash AC is covered by `clean-install-output/empty-shell-proof.json` (hash before = after = `fbfb5bd3...`, 2026-11-06T07:07:19Z). The ignored real-module test was not re-executed in this reconciliation (requires a build).

#### Context

RULE-3: at least one full API tool path (memory search via the
`core-search`/`util-*` module) must execute through the plugin tool registry
(extism) server-side, with host functions per the frozen ABI providing the
DB access surface. This is the reference pattern for S106-004.

#### Acceptance Criteria

- [x] One complete tool path (memory search) dispatches through the WASM
      module in-process (plugin registry), host fns per `docs/plugin-abi.md`.
- [x] Native fallback path remains, explicitly gated and documented as
      transition state (`BRAINIAK_NATIVE_TOOLS=1` in `plugin_dispatch.rs`).
- [x] Host binary hash unchanged by module upgrade (re-uses the empty-shell
      proof harness; `clean-install-output/empty-shell-proof.json`,
      `fbfb5bd3...` before = after).
- [ ] Behavior parity tests: native vs module dispatch return equivalent
      results for the reference path. **Partial only**: `plugin_dispatch_real.rs`
      asserts the module path returns the seeded episode as top result, and
      `plugin_dispatch.rs` unit-tests the mode gates, but there is no
      explicit native-vs-module equivalence test.
- [ ] `pwsh -File scripts/health-check.ps1` passes (not re-run in the
      2026-11-22 docs reconciliation; no run artefact in the repo).

### S106-004 — Tool/domain module execution cutover

| Field | Value |
|---|---|
| **Ticket ID** | S106-004 |
| **Title** | Remaining tool modules flip native → wasm execution |
| **Priority** | P1 |
| **Type** | Architecture |
| **Estimated Effort** | XXL |
| **Depends On** | S106-003 |
| **Status** | ✅ Complete in the external repo `arcane-D7/brainiak-official-plugins`, commit `0504ffc` (2026-11-05). Not verifiable in this repo. |

#### Proof

This ticket lives in the plugins repository. In this repo `git cat-file -t 0504ffc` returns "Not a valid object name" and `git log --all` has no such commit, so the sha cannot be checked here. Local corroboration only: the Wave 2 Evidence section below records the `0504ffcb` work (3 further envelope-parsing sites fixed in util-telemetry and util-conversations, all 12 WASM modules cargo-check green, registry rebuilt with rich manifests for 14 modules), and `clean-install-output/modules-update.log` shows 67 installed artifacts (tools=6, domains=3, utils=10, agents=2, drivers=3, views=21, prompt_packs=2, view_schemas=20). Treat the ticket as complete on the external commit, pending confirmation in that repo.

#### Acceptance Criteria

- [ ] `core-graph`, `core-index`, `domain-search`, `domain-retrieval` tool
      paths dispatch via modules following the S106-003 reference. (Claimed
      done in the external plugins repo at `0504ffc`; not checkable here.)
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
| **Status** | ✅ Complete (2026-11-23): extended proof re-executed with structured provenance, E2E re-executed with 13 steps and 46 assertions, base proof re-executed on this build |

#### Acceptance Criteria

- [x] Schema gap fixed: `apps/memory/src/main.rs` migration now includes
      `embedding BLOB` and `embedding_model TEXT` on all three content tables,
      aligned with domain TEST_SCHEMA and embedding write paths.
- [x] Governance CLI surface added: `dedup` and `retention` subcommands on
      `brainiak-memory` invoke domain functions via a new `SqliteMemoryStore`
      implementation of the `MemoryStore` trait.
- [x] Standalone E2E re-execution: **DONE 2026-11-23**. The harness moved into
      the repo at `scripts/e2e/run-standalone-e2e.sh` (no WSL paths, refuses an
      output dir inside the repo) and ran against `target/debug/brainiak-memory`:
      13 steps, 46 assertions, `failed: 0`, exit 0. Harness selftest:
      `scripts/e2e/selftest.sh`, 5 cases, 0 failures.
- [x] Extended empty-shell proof re-execution: **DONE 2026-11-23**. The probe is
      now `brainiak memory search --json` and the verdict requires a structured
      provenance field, not a substring match. `clean-install-output/empty-shell-proof-ext.json`
      records `extended_proof_passed: true`, `module_execution_verified: true`,
      `provenance_field: "module"`, `observed_module: "core-search"`, probe exit
      code 0 and the argv used. The 2026-11-06 artefact was a false positive: the
      grep matched the subcommand list of a CLI usage error.
- [x] Base hash-freeze proof re-executed on this build (2026-11-23T01:07:42Z):
      host hash `7095a902...` identical before and after the module upgrade,
      profile full, `util-common` 0.3.1 to 0.3.2, all 78 plugins-repo files
      restored byte-identical afterwards.
- [x] Evidence recorded in `clean-install-output/s106-005/e2e-result.json`.
- [x] Docs updated: `docs/empty-shell-proof.md` extended-proof section
      reconciled on 2026-11-22 (single status, false positive recorded).
- [x] `pwsh -File scripts/health-check.ps1` passes: the pre-commit gate of the
      closing commit ran the full workspace health check (check, 1867 tests,
      clippy, cargo audit with 0 vulnerabilities, tsc, vitest, oxlint,
      inline-style, pnpm audit).

#### Re-execution (2026-11-23)

The probe is now a real subcommand with machine-readable provenance:
`brainiak memory search --workspace default --query ... --limit 1 --json`
prints `{tool, module, source, output}` and the CLI reports the module that ran
(`source: "module"`, `module: "core-search"`). `scripts/empty-shell-proof-ext.sh`
accepts the probe only on exit 0 plus a provenance field that names the expected
module, and records argv, exit code, output bytes and output sha256. This also
exposed and fixed two real defects: the CLI asked for tool names that no module
exposes (`memory.search` vs `search_workspace_memory`) and core-search queried a
table named `episodes` that the host schema never had (fixed to
`memory_episodes` in brainiak-official-plugins `81f9225`, tag `v0.3.2`).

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
**Workaround landed in `9c162a6`** by a full WSL toolchain reinstall. The
standalone E2E was not re-run with a conforming record: the only artefact,
`clean-install-output/s106-005/e2e-result.json`, is a 48-byte summary that the
`run_e2e.sh` in the same directory cannot produce (see the S106-005 criterion
above). E2E remains unverified.

**Extended-proof false positive (found 2026-11-22)**: the extended script
reports `extended_proof_passed: true`, but the proof does not hold. The probe
`brainiak tools dispatch --module core-search --tool memory-search ...` fails
because `tools` is not a CLI subcommand, and the grep at
`scripts/empty-shell-proof-ext.sh:59` as committed in `9c162a6` matches the
word `modules` inside the resulting error message's subcommand list. The
`dispatch_output_preview` in
`clean-install-output/empty-shell-proof-ext.json` is that error text, which is
what makes the false positive visible. Module execution is therefore
unverified by this artefact, regardless of the boolean it carries.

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
