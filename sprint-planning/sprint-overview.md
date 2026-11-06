# Sprint Overview — Brainiak Memory System

**Last updated:** 2026-11-05 (S89 complete — trust tiers/consent `e078492`, marketplace view `1e7fb03`, split docs `4b6394d`; S105-002/003 closed — deploy key + minisign signing live; S90 in progress — read+write handlers on storage dispatch, CLI exceptions 5/7 converted; S75-003 kill-injection suite + S75-004 clean-install harness landed)
**Canonical source:** This file is the authoritative index for sprint status, ticket coverage, execution order, and the model-platform roadmap.

Legacy sprint specifications remain in `plan.md`. Sprints 58–66 have normalized `sprint.md` records reconstructed from verified commits, Sprints 67–75 cover the model platform, and Sprints 76–79 implement the agent harness (see [docs/harness-expansion-plan.md](../docs/harness-expansion-plan.md)).

## Sprint Summary Table

|   # | Priority | Focus                                                                               | Tickets | Effort | Status                                                                                 | Plan                                                  |
| --: | :------: | ----------------------------------------------------------------------------------- | ------: | ------ | -------------------------------------------------------------------------------------- | ----------------------------------------------------- |
|   1 |    P0    | Staging tree and validate-before-apply                                              |  legacy | legacy | ✅ Complete — `847e4f4`                                                                | [plan](sprint-1/plan.md)                              |
|   2 |    P1    | ToolRegistry, errors, BM25 symbol fix                                               |  legacy | legacy | ✅ Complete — `5e0ca43`                                                                | [plan](sprint-2/plan.md)                              |
|   3 |    P1    | Search tool modularization                                                          |  legacy | legacy | ✅ Complete — `51e161e`                                                                | [plan](sprint-3/plan.md)                              |
|   4 |    P1    | Task, backup, and Git tool extraction                                               |  legacy | legacy | ✅ Complete — `09eeeb1`                                                                | [plan](sprint-4/plan.md)                              |
|   5 |    P1    | HTTP, stdio, proxy, and JSON-RPC transport                                          |  legacy | legacy | ✅ Complete — `79738e6`                                                                | [plan](sprint-5/plan.md)                              |
|   6 |    P1    | Utility and context tool extraction                                                 |  legacy | legacy | ✅ Complete — `0c8263e`                                                                | [plan](sprint-6/plan.md)                              |
|   7 |    P1    | Core resolution and index loading                                                   |  legacy | legacy | ✅ Complete — `795e785`                                                                | [plan](sprint-7/plan.md)                              |
|   8 |    P1    | ToolRegistry dispatch and generated manifest                                        |  legacy | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-8/plan.md)                              |
|   9 |    P2    | Patch and parameter helper extraction                                               |  legacy | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-9/plan.md)                              |
|  10 |    P2    | Async MCP test migration                                                            |  legacy | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-10/plan.md)                             |
|  11 |    P1    | Storage modularization                                                              |  legacy | legacy | ✅ Complete — `80f7def`                                                                | [plan](sprint-11/plan.md)                             |
|  12 |    P1    | Unified error types                                                                 |  legacy | legacy | ✅ Complete — `ca7a0ed`                                                                | [plan](sprint-12/plan.md)                             |
|  13 |    P1    | AST, skeletonization, and LSIF foundation                                           |       7 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-13/plan.md)                             |
|  14 |    P1    | MCP modularization and branch-aware indexing                                        |  legacy | legacy | ✅ Complete (2026-06-12, `80eddaf`) — task evidence in ledger reconciliation; S14.3 branch-aware extension = open gap  | [plan](sprint-14/plan.md) · [ledger](ledger-reconciliation-2026-10-19.md) |
|  15 |    P2    | Documentation quality and version synchronization                                   |  legacy | legacy | ✅ Complete (2026-06-12, `7881ed8`) — docs + version sync verified in ledger                              | [plan](sprint-15/plan.md) · [ledger](ledger-reconciliation-2026-10-19.md) |
|  16 |    P1    | Authentication, egress, and platform security                                       |  legacy | legacy | ✅ Complete (2026-06-12, `86cde5e`) — all 9 security tasks verified in code                              | [plan](sprint-16/plan.md) · [ledger](ledger-reconciliation-2026-10-19.md) |
|  17 |    P1    | Data governance and AI infrastructure                                               |  legacy | legacy | ✅ Complete with documented residual (2026-06-12, `520a71c`) — S17.5 full DistilBERT upgrade = known TODO | [plan](sprint-17/plan.md) · [ledger](ledger-reconciliation-2026-10-19.md) |
|  18 |    P1    | Agentic control plane and semantic navigation                                       |  legacy | legacy | ✅ Complete (2026-06-12, `e1c8bbe`) — all 7 agentic-plane tasks verified in code                        | [plan](sprint-18/plan.md) · [ledger](ledger-reconciliation-2026-10-19.md) |
|  19 |    P0    | Security foundations and auth modes                                                 |  legacy | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-19/plan.md)                             |
|  20 |    P0    | Security hardening phase 2                                                          |       5 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-20/plan.md)                             |
|  21 |    P1    | AI pipeline optimization                                                            |       5 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-21/plan.md)                             |
|  22 |    P1    | Dashboard UX and accessibility                                                      |       9 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-22/plan.md)                             |
|  23 |    P0    | Critical security and performance fixes                                             |      12 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-23/plan.md)                             |
|  24 |    P1    | AI pipeline production readiness                                                    |       9 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-24/plan.md)                             |
|  25 |    P1    | Human oversight, privacy, and polish                                                |      10 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-25/plan.md)                             |
|  26 |    P1    | UX gap closure and security hardening                                               |       7 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-26/plan.md)                             |
|  27 |    P0    | Agent control and data persistence blockers                                         |       2 | legacy | ✅ Complete — UX-2703 + UX-2702 (sprint.md)                                            | [sprint](sprint-27/sprint.md)                          |
|  28 |    P0    | PII override critical fix                                                           |       1 | legacy | ✅ Complete — UX-2801 (sprint.md)                                                      | [sprint](sprint-28/sprint.md)                          |
|  29 |    P1    | Local AI gateway minimum compatibility                                              |       4 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-29/plan.md)                             |
|  30 |    P1    | Gateway provider adapters and capabilities                                          |       4 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-30/plan.md)                             |
|  31 |    P0    | Gateway secret firewall                                                             |       5 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-31/plan.md)                             |
|  32 |    P1    | Gateway context compiler                                                            |       5 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-32/plan.md)                             |
|  33 |    P1    | Conversation graph                                                                  |       4 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-33/plan.md)                             |
|  34 |    P1    | Tool runtime                                                                        |       3 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-34/plan.md)                             |
|  35 |    P1    | Observability and dashboard                                                         |       4 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-35/plan.md)                             |
|  36 |    P1    | Smart routing and fallback                                                          |       3 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-36/plan.md)                             |
|  37 |    P0    | Compatibility hardening and security                                                |       6 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-37/plan.md)                             |
|  38 |    P1    | GatewayPipeline vertical integration                                                |       7 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-38/plan.md)                             |
|  39 |    P1    | Context and graph runtime                                                           |       8 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-39/plan.md)                             |
|  40 |    P0    | Policy engine and secret firewall integration                                       |       8 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-40/plan.md)                             |
|  41 |    P1    | Tool runtime and multi-turn loop                                                    |       6 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-41/plan.md)                             |
|  42 |    P1    | Smart routing and error normalization                                               |       7 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-42/plan.md)                             |
|  43 |    P1    | Security tests and Copilot compatibility                                            |       7 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-43/plan.md)                             |
|  44 |    P1    | Storage, dashboard, and production safety                                           |       8 | legacy | ✅ Complete — verified in Git                                                          | [plan](sprint-44/plan.md)                             |
|  45 |    P0    | Critical security and bug fixes                                                     |       8 | legacy | ✅ Complete — `d4cf51b` + implementation commits                                       | [plan](sprint-45/plan.md)                             |
|  46 |    P1    | Performance critical fixes                                                          |       7 | legacy | ✅ Complete — `d4cf51b` + implementation commits                                       | [plan](sprint-46/plan.md)                             |
|  47 |    P0    | Security hardening and architecture                                                 |       7 | legacy | ✅ Complete — `d4cf51b` + implementation commits                                       | [plan](sprint-47/plan.md)                             |
|  48 |    P1    | Test coverage and code quality                                                      |       8 | legacy | ✅ Complete — `d4cf51b` + implementation commits                                       | [plan](sprint-48/plan.md)                             |
|  49 |    P1    | Documentation, polish, and final hardening                                          |      12 | legacy | ✅ Complete — `d4cf51b` + implementation commits                                       | [plan](sprint-49/plan.md)                             |
|  50 |    P1    | Brainiak terminal shell                                                             |       9 | legacy | ✅ Complete — `d4cf51b` + implementation commits                                       | [plan](sprint-50/plan.md)                             |
|  51 |    P0    | Terminal and MCP security                                                           |       8 | legacy | ✅ Complete — `e7306e9`                                                                | [plan](sprint-51/plan.md)                             |
|  52 |    P1    | Stub elimination and real implementations                                           |       6 | legacy | ✅ Complete — `643e266`                                                                | [plan](sprint-52/plan.md)                             |
|  53 |    P1    | Performance and scalability                                                         |       8 | legacy | ✅ Complete — `2ee9b2a`                                                                | [plan](sprint-53/plan.md)                             |
|  54 |    P1    | DevOps and distribution                                                             |       7 | legacy | ✅ Complete — `487f354`                                                                | [plan](sprint-54/plan.md)                             |
|  55 |    P2    | Documentation completeness                                                          |       9 | legacy | ✅ Complete — `f4d4e9b`                                                                | [plan](sprint-55/plan.md)                             |
|  56 |    P0    | Architecture cleanup and beta gate                                                  |       8 | legacy | ✅ Complete — `676012a` + `5005a13`                                                    | [plan](sprint-56/plan.md)                             |
|  57 |    P1    | Dashboard UX polish                                                                 |      19 | legacy | ✅ Complete — `83f8c11`, `435caca`, `9ffafd8`, `d4bd51a`, `786091b`                    | [plan](sprint-57/plan.md)                             |
|  58 |    P0    | MCP critical fixes: AST, context, terminal                                          |       4 | XL     | ✅ Complete — `7af7de5`                                                                | [sprint](sprint-58/sprint.md)                         |
|  59 |    P1    | MCP quality: FTS5, persistence, schemas                                             |       5 | L      | ✅ Complete — `d79b789`                                                                | [sprint](sprint-59/sprint.md)                         |
|  60 |    P1    | MCP reliability and incremental indexing                                            |       4 | XL     | ✅ Complete — `9a01096`                                                                | [sprint](sprint-60/sprint.md)                         |
|  61 |    P1    | Indexing foundations, themes, parsers, pagination, and cache                        |       4 | L      | ✅ Complete — `b7d4318`; legacy dead-code plan pending                                 | [sprint](sprint-61/sprint.md)                         |
|  62 |    P1    | Semantic search and cross-crate graph                                               |       5 | L      | ✅ Complete — `3a4d402`                                                                | [sprint](sprint-62/sprint.md)                         |
|  63 |    P1    | Tool pipeline and ANN integration                                                   |       5 | XL     | ✅ Complete — `0a461b9`                                                                | [sprint](sprint-63/sprint.md)                         |
|  64 |    P1    | Composition DSL and index scale                                                     |       5 | XL     | ✅ Complete — `137e30b`                                                                | [sprint](sprint-64/sprint.md)                         |
|  65 |    P1    | Distributed cache and index snapshots                                               |       5 | XL     | ✅ Complete — `437e280`                                                                | [sprint](sprint-65/sprint.md)                         |
|  66 |    P1    | Tool schemas, rate limiting, and prefetch                                           |       5 | L      | ✅ Complete — `fff1109`                                                                | [sprint](sprint-66/sprint.md)                         |
|  67 |    P1    | Capability-aware model contracts and catalog                                        |       5 | L      | ✅ Complete — commits `8654f5c`, `1acb093`, `3a2a023`, `8db28f4`, `c059d6e`            | [sprint](sprint-67-p1-model-catalog/sprint.md)        |
|  68 |    P1    | Hardware profiling and secure model installation                                    |       5 | XL     | ✅ Complete — commits `67a2aa3`, `0d5d974`, `bc39f34`, `853b102`, `5d79991`            | [sprint](sprint-68-p1-model-installation/sprint.md)   |
|  69 |    P1    | Native ONNX embedding runtime                                                       |       5 | XL     | ✅ Complete — `04205bc`                                                                | [sprint](sprint-69-p1-native-onnx/sprint.md)          |
|  70 |    P1    | Independent resident model stacks                                                   |       5 | XL     | ✅ Complete — `2b8bbbc`                                                                | [sprint](sprint-70-p1-resident-stacks/sprint.md)      |
|  71 |    P1    | Optional accelerated backends                                                       |       5 | XXL    | ✅ Complete — NPU (AI Boost), GPU (Arc B390 Vulkan+OpenVINO), CPU all device-certified | [sprint](sprint-71-p1-accelerated-backends/sprint.md) |
|  72 |    P1    | Index manager and vector-space integration                                          |       5 | XXL    | ✅ Complete                                                                            | [sprint](sprint-72-p1-index-manager/sprint.md)        |
|  73 |    P1    | Model control plane and dashboard                                                   |       5 | XL     | ✅ Complete — health check passed; runtime certification continues in S74              | [sprint](sprint-73-p1-model-control-plane/sprint.md)  |
|  74 |    P1    | Model benchmarks and device certification                                           |       5 | XL     | ✅ Complete — full NPU/GPU/CPU certification matrix 2026-08-30                         | [sprint](sprint-74-p1-model-certification/sprint.md)  |
|  75 |    P1    | Model platform production hardening                                                 |       5 | XL     | 🔄 Active — 001/002/005 complete; 003/004 blocked on clean-machine + NPU/GPU evidence | [sprint](sprint-75-p1-model-hardening/sprint.md)      |
|  76 |    P0    | Harness core: registry, MCP migration, context engine, cache, masking, headless run |       6 | XL     | ✅ Complete — brainiak-harness crate + McpToolProvider + brainiak run                  | [sprint](sprint-76-p0-harness-core/sprint.md)         |
|  77 |    P1    | Harness memory: failure episodes, distillation, skill library, sessions             |       6 | XL     | ✅ Complete — memory_store, distillation, skills, compaction + E2E                     | [sprint](sprint-77-p1-harness-memory/sprint.md)       |
|  78 |    P1    | Harness intelligence: triage router, thinking matrix, streaming, metrics            |       5 | XL     | ✅ Complete — Anthropic client, triage in loop, metrics.rs, sessions cmd               | [sprint](sprint-78-p1-harness-intelligence/sprint.md) |
|  79 |    P2    | Harness surfaces: hooks, TUI REPL, VS Code Copilot Chat integration                 |       5 | XXL    | ✅ Complete — hooks.rs, vscode-extension (LM tools + @brainiak), docs/harness.md       | [sprint](sprint-79-p2-harness-surfaces/sprint.md)     |

feat/sprint-80-execution
| 80 | P0 | Dependency vulnerability cleanup: js-yaml, vitest, audit gate | 5 | S/M | ✅ Complete (feat/sprint-80-execution, 2026-09-13) | [sprint](sprint-80-p0-dependency-audit/sprint.md) |
| 81 | P1 | Plugin architecture: WASM tool plugins, prompts-as-files, hash discipline | 6 | XL | ✅ Complete (main, 2026-09-14) | [sprint](sprint-81-p1-plugin-architecture/sprint.md) |
| 82 | P0 | Full modularization: every service becomes an installable module, shell stays empty | 10 | XXL | ✅ Complete (main, 2026-09-14) | [sprint](sprint-82-p0-full-modularization/sprint.md) |
| 83 | P0 | WASM tool port: brainiak-pdk, all native modules to sandbox, boundary gate enforced | 8 | XXL | ✅ Complete (main, 2026-09-15) | [sprint](sprint-83-p0-wasm-tool-port/sprint.md) |
| 84 | P0 | CLI decoupling: zero migrated crates in host, BOUNDARY enforced, hash-stable shell | 6 | XL | ✅ Complete (main, 2026-09-15) | [sprint](sprint-84-p0-cli-decoupling/sprint.md) |
| 85 | P1 | Host bridges: storage handle, policy egress, provider driver ABI, tool streaming, sandbox hardening | 5 | XL | ✅ Complete (main, 2026-09-15) | [sprint](sprint-85-p1-host-bridges/sprint.md) |
| 86 | P1 | Module marketplace: signed CI releases, update channel, discoverability, dev SDK, UI surfaces | 5 | L | ✅ Complete (main, 2026-09-15) | [sprint](sprint-86-p1-module-distribution/sprint.md) |
| 87 | P0 | Real runners & wiring: backup/agent/driver binaries do real work, storage bridge end-to-end | 4 | XL | ✅ Complete (main, 2026-09-16) | [sprint](sprint-87-p0-runners-and-wiring/sprint.md) |
| 88 | P0 | Base UI shell: Hermes-inspired view host, ui-base + settings-core plugins (UI itself is a plugin) | 5 | XXL | ✅ Complete (main, 2026-09-16) | [sprint](sprint-88-p0-ui-shell-plugin/sprint.md) |
| 89 | P1 | Hermes UI polish + marketplace: official plugins private repo, external plugin trust tiers, signing readiness | 5 | XL | ✅ Complete (2026-11-05) — S89-001 i18n; S89-002 repo split (registry live, 14 modules, `aa8e87e..16a60cf`); S89-003 trust tiers + consent hardening `e078492`; S89-004 marketplace view `1e7fb03`; S89-005 split docs `4b6394d` | [sprint](sprint-89-p1-hermes-ui-official-plugins/sprint.md) |
| 90 | P0 | Zero-linkage finale: API handlers to modules, exceptions closed, empty-shell proof, MSIX installer | 5 | XXL | ✅ Complete (2026-11-05) — read+write handlers on storage dispatch `daf5499`,`48d9cc3`; CLI exceptions 6/7 (subagent/agents/conversations/index/models → process runners + WASM + host-api, direct deps 17→11); telemetry crash-hook = documented in-process exception; **empty-shell proof PASSED** (`952177d`: host hash byte-identical across full module upgrade cycle in clean WSL); signed installer bundle + first-run module pack `ac28b2d` | [sprint](sprint-90-p0-zero-linkage-finale/sprint.md) |
| 91 | P0 | Interactive Orb: canvas-2D per-project orb explorer, one node kind at a time, sequential navigation | 5 | M | ✅ Complete (main, 2026-09-16) | [sprint](sprint-91-p0-interactive-orb/sprint.md) |
| 92 | P0 | shadcn foundation: Tailwind v4, OKLCH token mapping, dual-mode CSS, 16 primitives installed | 4 | M | ✅ Complete (main, 2026-09-22) — parity verified dark+light on /dev/theme | [sprint](sprint-92-p0-shadcn-foundation/sprint.md) |
| 93 | P0 | shadcn core components: replace 9 leaf primitives with drop-in shadcn delegates, gallery baseline | 10 | L | ✅ Complete (main, 2026-09-23) — 10 tickets, gallery baseline committed | [sprint](sprint-93-p0-shadcn-core-components/sprint.md) |
| 94 | P0 | shadcn migration: all UI surfaces (pages + organisms + chat), 726 inline styles → utilities, drop-in plugin UI platform (theme tokens + view styling contract) | 10 | XXL | ✅ Complete (main, 2026-09-23) — 633/659 blocks converted (96%); plugin platform landed; legacy CSS retirement deferred to S96 | [sprint](sprint-94-p0-shadcn-page-migration/sprint.md) |
| 95 | P1 | shadcn shell + command UX: Sidebar/TopBar/Terminal, unified cmdk palette, theme parity, cleanup | 5 | L | ✅ Complete (main, 2026-09-23) — 5 tickets, shell+palette on shadcn, dead CSS pruned, docs updated | [sprint](sprint-95-p1-shadcn-shell-chat-cleanup/sprint.md) |
| 96 | P0 | Retire legacy CSS string: migrate class call sites, move Hermes tokens to static CSS, enable Tailwind preflight | 1 | XL | ✅ Complete (main, 2026-09-24) — 529 className sites converted, CSS injection deleted, preflight enabled, dark/light smoke check passed | [sprint](sprint-96-p0-legacy-css-retirement/sprint.md) |
| 97 | P0 | Routing contract and product-boundary baseline | 3 | L | ✅ Complete — `8008074` + `17780eb`; health check passed | [sprint](sprint-97-p0-routing-contracts/sprint.md) |
| 98 | P0 | Product contracts and package manifest | 5 | XL | ✅ Complete — `332b830`; health check passed | [sprint](sprint-98-p0-contracts-manifest/sprint.md) |
| 100 | P0 | CLI build profiles and composition validation | 3 | XL | ✅ Complete — `ed9a014`; five profiles built/smoked and health check passed | [sprint](sprint-100-p0-build-profiles/sprint.md) |
| 99 | P0 | Standalone Memory product | 3 | XL | ✅ Complete — `b45498b`; clean-machine flow, token auth, schema and ANN recovery passed | [sprint](sprint-99-p0-memory-product/sprint.md) |
| 101 | P0 | Independent MCP, Gateway, Sandbox, and runtime products | 8 | XXL | ✅ Complete — `b3dfc18`, `1004308`, `b1c9344`, `3c221f4`, `1fca847`, `02e456a`, `7c67035`; health check passed per ticket | [sprint](sprint-101-p0-product-services/sprint.md) |
| 103 | P0 | Harness runtime completion | 3 | XL | ✅ Complete — `474ea7b`, `a4e53f2`, `cc131a5`, `38d90bc`; working set, lifecycle events, budgets, reconnect, dedup, and dashboard adapter | [sprint](sprint-103-p0-harness-completion/sprint.md) |
| 102 | P0 | Stable installer and signed package registry | 4 | XXL | ✅ Complete — `0e06b82`, `845d394`; signed publication, activation/recovery with persisted recovery points, migration coordinator, and complete bundle | [sprint](sprint-102-p0-installer-registry/sprint.md) |
| 104 | P0 | Independent product certification and beta v2 | 4 | XXL | ✅ Complete — certification report at `docs/independent-product-certification.md`; S75/S89/S90 external variants remain blocked by design | [sprint](sprint-104-p0-independent-product-certification/sprint.md) |
| 106 | P0 | Domain responsibility cutover: domains own intelligence, protocols at the edges, modules execute | 5 | XXL | ✅ Complete (2026-11-06) — embedding protocol `f22153f`; real-module dispatch proven `5bab3e0` (3 runtime bugs fixed); governance as domain `615ea40`; plugins envelope+rich manifests `0504ffc`; standalone E2E + extended empty-shell proof PASSED | [sprint](s106-p0-domain-responsibility-cutover/sprint.md) |
| 105 | P1 | Multi-platform packaging, signing, and CI standards | 5 | M–L | 🔄 Mostly complete (2026-11-05) — S105-001/004/005 implemented; S105-002 deploy key + registry wiring ✅ `83ec67e`; S105-003 minisign signing + secrets ✅; only S105-004's GitHub-hosted matrix remains blocked on billing (local signed pipeline `c2145e6` is the workaround in production) | [sprint](sprint-105-p1-multiplatform-standards/sprint.md) |

## Blocked sprints (require external resources)

These sprints cannot be completed from this workspace alone. Each lists the
concrete external resource that unblocks it.

| Sprint | Blocked tickets | External requirement |
| -----: | --------------- | -------------------- |
| 75 | S75-003 (full kill-injection), S75-004 (packaging validation) | A **dedicated clean machine on any supported OS (Linux/macOS/Windows)** for install/upgrade/uninstall validation and **real NPU/GPU device evidence**. S75-001/002/005 are complete. **S75-002 is also complete** (verified 2026-10-19 — sprint.md ticket row corrected). |
| 89 | S89-002, S89-003, S89-004, S89-005 | The **private `arcane-D7/brainiak-official-plugins` repository** (under the arcane-D7 org, not Freitas-MA) — ✅ **created 2026-10-17**, still holding only a README as of 2026-10-19; remaining: deploy key + registry wiring (S105-002), signing workflow (S105-003), plugin content. S89-001 is complete. S89-005 additionally requires S105-001 (multi-platform docs). |
| 90 | all | Depends on S89 (repo split) and is a multi-week `brainiak-api` boundary refactor (42 transitive violations reported by `scripts/check-host-boundary.ps1`). S90-005 (release) additionally requires S105-001/S105-003. |

## Product Independence Coverage Matrix

### Corrected execution order

```text
S97 → S98 → S100-base → S99 → S101 → S103 → S102-final → S104
```

S100 provides the composition/build infrastructure needed to certify the
standalone Memory product. S98-005 starts the resolver foundation; S102
completes registry lifecycle, activation, migration, rollback, and complete
bundle composition after the standalone products exist.

S75, S89, and S90 are variant tracks, not global blockers: S75 applies to
Windows/NPU/GPU variants, S89 to official-plugin distribution, and S90 to the
zero-linkage host variant. Memory/core/gateway-only variants may be certified
without those external tracks.

| Requirement | Sprint | Tickets | Coverage |
|---|---:|---|---|
| Route consolidation and product ownership are executable and tested | 97 | S97-001..003 | Removes duplicate legacy declarations and records independence criteria, owners, and exceptions |
| Stable package/protocol/ABI/storage/trust contracts | 98 | S98-001..005 | Manifest, trust roots, event/error envelopes, migrations, ANN identity, and resolver foundation |
| CLI compositions can build without optional products | 100 | S100-001..003 | Additive compositions, build matrix, independent artifacts, SBOM, and provenance |
| Memory usable without full Brainiak | 99 | S99-001..003 | Public memory API, memory CLI/server, migration, backup, concurrency, and ANN recovery |
| MCP/Gateway/Sandbox/runners independently distributable | 101 | S101-001..008 | Provider decomposition plus standalone Gateway, Sandbox, Harness, Desktop, VS Code, and plugin lifecycle |
| Harness product-complete and replay-safe | 103 | S103-001..003 | Working set, lifecycle ordering, reconnect, deduplication, replay safety, budgets, and adapter |
| Stable installer with independent package releases | 102 | S102-001..004 | Signed publication, activation/recovery, migration/rollback coordinator, and locked complete bundle |
| Beta v2 independent-product certification | 104 | S104-001..004 | Clean installs, mixed versions, variant-specific blockers, release rehearsal, and evidence |

## Harness Coverage Matrix

Maps the gaps from [docs/harness-expansion-plan.md](../docs/harness-expansion-plan.md) (W1–W9) to harness sprints:

## shadcn Migration Coverage Matrix

Maps the UI-migration requirements (audit §17 + migration assessment 2026-09-22) to sprints 92–95:

| Requirement | Sprint | Tickets | Coverage |
|---|---:|---|---|
| Tailwind v4 + shadcn CLI + `components.json` | 92 | S92-001 | Foundation operational, smoke route proves render |
| OKLCH Hermes tokens preserved in shadcn theme | 92 | S92-002 | Token map, both themes, side-by-side proof page |
| Legacy CSS coexists during migration | 92 | S92-003 | Preflight scoped; pixel-identical baseline |
| Exact primitive set installed (16) | 92 | S92-004 | Inventory-driven `components/ui/` |
| Leaf components become shadcn delegates | 93 | S93-001..009 | 8 components + Alert, drop-in APIs |
| Visual regression contract | 93 | S93-010 | `/dev/gallery` + committed baseline screenshots |
| 24 pages converted (726 inline styles → 0) | 94 | S94-002..007 | 6 waves, app-wide lint guard prevents regressions |
| Organism internals converted (app-wide guard) | 94 | S94-007, S95-001 | src/organisms + src/components + src/chat under the same rule |
| Chat surfaces on shadcn (inspector drawer) | 94 | S94-008 | ChatHome + transcript + composer |
| Single styling system (legacy CSS deleted) | 94 | S94-009 | Preflight enabled app-wide |
| **Drop-in plugin UI platform (pages + theme overrides)** | 94 | S94-010 | Tailwind preset for plugins, DeclarativeViewRenderer on host primitives, consent-gated `theme.tokens` overrides, fixture plugin |
| Shell organisms (rail, topbar, terminal) | 95 | S95-001 | Tailwind + Sheet responsive |
| Unified command palette (cmdk) | 95 | S95-002 | Palette + search merged, GlobalSearch deleted |
| Theme parity + reduced motion app-wide | 95 | S95-003 | Sweep dark/light, a11y motion |
| Dead code + deps pruned | 95 | S95-004 | atoms/molecules slimmed to by-design set |
| Docs reflect final system | 95 | S95-005 | dashboard-guide, AGENTS.md, audit §17.4 |

## Harness Coverage Matrix (legacy)

| Harness plan gap                                                  | Sprint | Tickets                   | Coverage                                                                       |
| ----------------------------------------------------------------- | -----: | ------------------------- | ------------------------------------------------------------------------------ |
| W1 Tool registry + Context-as-a-Variable engine                   |     76 | S76-001, S76-003          | Harness crate with token-budgeted context sections                             |
| W2 MCP tools inside the loop                                      |     76 | S76-002                   | Same 25 public tools via harness adapter                                       |
| W3 Thinking routing + triage (first prompt decides configuration) |     78 | S78-001, S78-002          | Triage call at low effort via picker model                                     |
| W4 Cache-friendly context policy                                  |     76 | S76-004                   | Stable prefix, per-provider cache detection                                    |
| W5 Hybrid masking (project vs skill)                              |     76 | S76-005                   | Rewrite of context vs tool-layer masking                                       |
| W6 Headless run + failure episodes + skill library                | 76, 77 | S76-006, S77-001–S77-003  | JSON events, distillation with docs/web cross-reference, `~/.brainiak/skills/` |
| W7 Hooks + session persistence/resume + compaction                | 77, 79 | S77-004, S77-005, S79-001 | SQLite sessions, protected compaction, lifecycle hooks                         |
| W8-TUI streaming REPL                                             |     79 | S79-002                   | ratatui over the loop event stream                                             |
| W8-Copilot tools + `@brainiak` participant                        |     79 | S79-003, S79-004          | LM Tools registration + full harness chat participant                          |
| W9 Streaming loop + cost/effort metrics                           |     78 | S78-003, S78-004, S78-005 | stream_chat, token accounting, routing proof                                   |

## Finding Coverage Matrix

| Finding or requirement                                               |         Sprint | Tickets                            | Coverage                                                        |
| -------------------------------------------------------------------- | -------------: | ---------------------------------- | --------------------------------------------------------------- |
| Model area of operation must be visible                              |         67, 73 | S67-001, S67-002, S73-004          | Capabilities are explicit and shown in the catalog/UI           |
| Independent embedding, reranker, generation, and summarization roles |         67, 70 | S67-001, S70-001, S70-005          | Role contracts and isolated bindings                            |
| Embedding plus reranker can remain resident                          |         70, 74 | S70-002–S70-005, S74-003           | Always-loaded policy, admission, latency and RSS benchmark      |
| Presets with pros and cons                                           |         68, 73 | S68-002, S73-003, S73-004          | Explainable preview and configurable overrides                  |
| Installed/enabled/loaded/active distinction                          |     68, 70, 73 | S68-003, S70-002, S73-002–S73-005  | Persisted state machine and dashboard states                    |
| No implicit download or load                                         | 68, 70, 73, 75 | S68-004, S70-002, S73-003, S75-005 | Consent, activation, and release gates                          |
| Native Rust ONNX path                                                |             69 | S69-001–S69-005                    | `tokenizers` plus `ort`, reusable session, validation           |
| OpenAI-compatible remote option                                      |     67, 69, 73 | S67-005, S69-004, S73-001          | Remote recipe remains first-class                               |
| Intel NPU without installing every provider                          |     68, 71, 74 | S68-001, S71-001–S71-003, S74-004  | Provider discovery, selected registration, device certification |
| GGUF/llama.cpp fallback                                              |             71 | S71-004                            | Loopback sidecar, pooling, idle sleep, unload                   |
| Phi Silica/Aion uncertainty and Windows packaging                    |         71, 75 | S71-005, S75-004                   | Readiness test and package-identity decision                    |
| Persistent vector-space isolation                                    |         67, 72 | S67-003, S72-002–S72-004           | Manifest identity and generation-safe ANN                       |
| Persistent ANN off query path                                        |             72 | S72-001, S72-003                   | IndexManager and atomic ANN generations                         |
| Quality/resource evidence before recommendation                      |         74, 75 | S74-001–S74-005, S75-005           | Corpus benchmark, device matrix, release gate                   |
| Secure update, removal, rollback, and crash recovery                 |         68, 75 | S68-003–S68-005, S75-001–S75-003   | Registry state machine and failure injection                    |
| Dead-code cleanup plan in legacy S61                                 |             61 | `sprint-61/plan.md`                | Remains pending; not conflated with commit `b7d4318`            |

## Execution Order

```mermaid
graph TD
    S66[Sprint 66 complete] --> S67[Sprint 67 contracts and catalog]
    S67 --> S68[Sprint 68 installer and hardware]
    S68 --> S69[Sprint 69 native ONNX]
    S69 --> S70[Sprint 70 resident stacks]
    S70 --> S71[Sprint 71 NPU, GGUF, Windows AI]
    S69 --> S72[Sprint 72 IndexManager and ANN]
    S70 --> S72
    S68 --> S73[Sprint 73 API and dashboard]
    S70 --> S73
    S71 --> S74[Sprint 74 benchmarks and certification]
    S72 --> S74
    S73 --> S75[Sprint 75 production hardening]
    S74 --> S75
```

### Parallelization Policy

- S67 must complete before any model recipe is installable.
- S68 and the catalog work are sequential because installer state depends on descriptor and recipe contracts.
- S69 and S70 are sequential: the stack manager must bind real runtime sessions.
- S71 may begin after S70 and can run in parallel with the early S72 work.
- S73 may begin after the persisted registry and stack contracts exist, but activation UI must remain feature-gated until runtime tests pass.
- S74 and S75 are release gates; no model preset may be marked `production_recommended` before they pass.

## Expected Outcomes

| Outcome                           | Baseline                                  | Target after Sprint 75                                          | Evidence                          |
| --------------------------------- | ----------------------------------------- | --------------------------------------------------------------- | --------------------------------- |
| Model capability visibility       | No capability catalog                     | Every model declares one or more concrete roles                 | Catalog schema and UI tests       |
| User control over residency       | No independent stack policy               | Per-role `OnDemand`, `KeepWarm`, or `AlwaysLoaded`              | Stack lifecycle tests             |
| Loaded local models by default    | Unspecified                               | Zero at startup; explicit activation required                   | No-consent/no-load tests          |
| Resident retrieval stack          | No embedding/reranker stack               | Optional embedding plus reranker within measured budget         | S70/S74 benchmark                 |
| Vector compatibility              | Partial model/dimension metadata          | Zero incompatible vector generations accepted                   | Manifest and adversarial tests    |
| NPU truthfulness                  | Availability only                         | Actual provider/device recorded; hidden fallback rate 0         | Device certification              |
| Remote provider support           | Existing OpenAI-compatible embedding path | Preserved for every supported remote role                       | Regression tests                  |
| Installation integrity            | No model installer                        | Pinned revision, SHA-256, atomic install, resumable download    | Installer failure-injection tests |
| Production recommendation quality | Model-card assumptions                    | Recommendation status backed by Brainiak corpus/device evidence | Benchmark and release report      |
| Full workspace validation         | Existing health script                    | Every implementation sprint passes `scripts/health-check.ps1`   | CI/health-check output            |

## Model Platform Release Gate

A model recipe or preset may be marked `production_recommended` only when all of the following are true:

- Its declared capabilities match the role contracts used by Brainiak.
- Its artifact revision, files, license, and SHA-256 hashes are pinned and verified.
- Its smoke test, unload path, failure handling, and rollback path pass.
- Its quality and resource benchmarks exist for the target corpus and device.
- Its actual execution provider is recorded, including any allowed fallback.
- Its aggregate resident budget has passed preflight and measured peak RSS checks.
- Its privacy/data-flow policy and secret handling pass adversarial tests.
- `pwsh -File scripts/health-check.ps1` passes, with `-WithUI` when desktop packaging is affected.

## Documentation State

- `sprint-planning/README.md` is retained as a historical navigation document and now points to this overview.
- `sprint-planning/sprint-58` through `sprint-66` contain normalized `sprint.md` records plus their original `plan.md` files.
- `sprint-planning/sprint-67-p1-model-catalog` through `sprint-75-p1-model-hardening` contain the new implementation plans.
- The model architecture source document is [AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md](../docs/deprecated/audit/AGENTIC-CONTEXT-IMPROVEMENT-PLAN-2026-08-26.md).
- S67–S69 implementation tickets are complete; S70–S75 remain ordered release work.








