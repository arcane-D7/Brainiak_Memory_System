# Brainiak Module Catalog (Sprint 82)

Every Brainiak capability ships as an installable module. The host shell
(`brainiak`, `brainiak-desktop`) is a fixed-hash loader — see
[plugin-abi.md](plugin-abi.md) for the frozen ABI contract.

> **S89-002 repo split:** the official module _sources_ (core-_,
> domain-_, util-\*, ui-base, settings-core) live in the private
> [`arcane-D7/brainiak-official-plugins`](https://github.com/arcane-D7/brainiak-official-plugins)
> repository. This repo keeps the host, PDK, and ABI contract. Build the
> official registry locally with
> `bash scripts/publish-registry.sh` in that repo.

Install everything:

```bash
brainiak modules install
```

List what is installed:

```bash
brainiak modules list
```

## Tool modules (`~/.brainiak/modules/tools/`)

| Module         | Tools                                                                              | Execution                   |
| -------------- | ---------------------------------------------------------------------------------- | --------------------------- |
| `core-files`   | read_file, write_file, preview_patch, apply_patch, list_directory                  | native (wasm after cutover) |
| `core-search`  | search_workspace, search_workspace_memory, search_global_knowledge, search_symbols | native                      |
| `core-index`   | rebuild_index, skeletonize_file, symbol_skeleton                                   | native                      |
| `core-graph`   | build_graph, graph_traverse, export_graph                                          | native                      |
| `core-context` | prepare_context_pack, create_task, update_task_status                              | native                      |
| `core-system`  | run_terminal_command, git_status, backup_workspace                                 | native                      |

## Domain modules (`~/.brainiak/modules/domains/`)

| Module             | Tools                             | Prompt packs    |
| ------------------ | --------------------------------- | --------------- |
| `domain-retrieval` | retrieval.query, retrieval.rerank | retrieval-query |
| `domain-graph`     | graph.build, graph.god_nodes      | graph-traverse  |
| `domain-search`    | search.hybrid, search.files       | —               |

## Utility modules (`~/.brainiak/modules/utils/`)

| Module               | Tools                                                 | Notes                                   |
| -------------------- | ----------------------------------------------------- | --------------------------------------- |
| `util-ast`           | ast.skeleton, ast.symbols                             |                                         |
| `util-conversations` | conversations.search, conversations.compact           |                                         |
| `util-telemetry`     | telemetry.status                                      | **OFF by default**, double consent gate |
| `util-audit`         | audit.list, audit.export                              |                                         |
| `util-techstack`     | techstack.detect                                      |                                         |
| `util-mcp`           | mcp.status, mcp.register_client                       |                                         |
| `util-memory`        | memory.add_event, memory.add_episode, memory.add_fact |                                         |
| `util-git`           | git.history, git.branch                               |                                         |
| `util-tool-schema`   | schema.validate                                       |                                         |
| `util-app-service`   | service.status                                        |                                         |

## Agent modules (`~/.brainiak/modules/agents/`)

| Module            | Tools                                        | Packs                                |
| ----------------- | -------------------------------------------- | ------------------------------------ |
| `agent-subagents` | agent.setup, agent.create, agent.run         | `brainiak-agent-*` binaries on PATH  |
| `agent-skills`    | skills.create, skills.approve, skills.search | seed skills in `~/.brainiak/skills/` |

## Provider drivers (`~/.brainiak/drivers/`)

| Driver              | Capabilities            |
| ------------------- | ----------------------- |
| `anthropic`         | thinking, tools, vision |
| `openai_compatible` | thinking, tools         |
| `ollama`            | tools                   |

## UI views (`~/.brainiak/views/`)

21 dashboard pages as view extensions (20 declarative + 1 webview for
Graph 3D). The shell renders declarative views from JSON schemas; webviews
are sandboxed local paths or https URLs.

## Service binaries (on `PATH`)

`brainiak-sync`, `brainiak-backup`, `brainiak-sandbox`, `brainiak-terminal`,
`brainiak-indexer` — each supports `--version` and `manifest`.

## Cutover status

- [x] Module manifests for all surfaces (S82-002..S82-008)
- [x] `brainiak modules install|list` (S82-009)
- [x] Host allowlist guard (`scripts/check-host-boundary.ps1`) — enforced
      once tool execution moves fully to WASM (follow-up sprint: WASM port
      of native-`execution` modules; extism tool SDK + wasm32-wasip1 builds)
- [x] Consent + policy gates apply to every module (S81 infrastructure)
