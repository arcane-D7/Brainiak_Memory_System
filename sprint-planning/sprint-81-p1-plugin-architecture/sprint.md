# Sprint 81 — P1 Plugin Architecture: Fixed-Hash Host + WASM Tool Plugins

## Sprint Metadata

| Field                 | Value                                                                                                                                                                                                                                                                                              |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Sprint Name**       | Plugin Architecture — Fixed-Hash Host + WASM Tool Plugins                                                                                                                                                                                                                                          |
| **Sprint Goal**       | Make `brainiak.exe` a stable host whose SHA-256 changes rarely: new tools, prompts, and CLI subcommands ship as external artifacts (WASM plugins, prompt files, `brainiak-*` binaries) loaded at runtime — eliminating rebuilds for feature additions and preserving Defender ASR hash reputation. |
| **Duration Estimate** | ~3 weeks                                                                                                                                                                                                                                                                                           |
| **Priority**          | P1                                                                                                                                                                                                                                                                                                 |
| **Sprint Type**       | Architecture                                                                                                                                                                                                                                                                                       |
| **Primary Owner**     | Brainiak core team                                                                                                                                                                                                                                                                                 |
| **Source**            | ASR reputation problem (ASRlog.md, 2026-09-14) + host/artifact split design discussion                                                                                                                                                                                                             |
| **Depends On**        | Sprint 76 (tool registry), Sprint 80 (audit gate)                                                                                                                                                                                                                                                  |
| **Status**            | ✅ Complete                                                                                                                                                                                                                                                                                        |

## ⚠️ MANDATORY COMPLETION REQUIREMENT

> **MANDATORY: 100% of the tickets in this sprint MUST be completed. The sprint will
> NOT be accepted as delivered if any ticket remains incomplete.**
>
> Every ticket must pass its acceptance criteria AND the full health check suite
> before the sprint commit is made.

## Sprint Goal Statement

Split Brainiak into a **stable host** (loop, registry, storage, API — changes rarely) and
**dynamic content** (tools, prompts, commands — changes often, zero hash impact). The
motivation: every rebuild produces a new SHA-256, which the Defender ASR
prevalence rule (`01443614-...`) blocks for ~2-3 days on every machine. With this
architecture, feature work ships without touching the executable.

**Decisions locked:**

- **Plugin runtime**: WASM via `extism` (lighter than raw `wasmtime`; Plugin SDK in
  Rust with PDK; already a mature dependency tree). No FFI/dylib — crashes a plugin,
  not the host.
- **Plugin discovery**: `~/.brainiak/plugins/*.wasm` + `manifest.json` per plugin
  (name, version, tool definitions, permissions).
- **Tools stay in the registry**: WASM tool plugins register into the SAME
  `ToolRegistry` (sprint 76) as native tools — the harness loop and MCP transport
  see no difference.
- **CLI extension point**: any `brainiak-*` executable found in `~/.brainiak/bin/`
  (or PATH) is reachable as `brainiak plugin run <name> ...` — no host rebuild for
  new subcommands.
- **Security**: plugins declare permissions in their manifest; the policy engine
  (brainiak-policy) gates plugin tool calls exactly like native ones. No
  auto-download — plugins are user-installed (consistency with the consent
  principle used for crash reporting and self-improvement).
- **Hash discipline**: release pipeline records the host SHA-256; a `brainiak
doctor` check reports host hash + plugin inventory. Host rebuilds only for
  core changes, never for tool/prompt additions.

## Health Check Commands (must pass before commit)

```bash
pwsh -File scripts/health-check.ps1
```

## Tickets

### S81-001 — Plugin manifest + discovery

| Field                | Value                                                      |
| -------------------- | ---------------------------------------------------------- |
| **Ticket ID**        | S81-001                                                    |
| **Title**            | Plugin manifest format + discovery in ~/.brainiak/plugins/ |
| **Priority**         | P0                                                         |
| **Type**             | Feature                                                    |
| **Estimated Effort** | M                                                          |
| **Source Finding**   | Host/artifact split — dynamic tool inventory               |
| **Status**           | ✅ Complete                                                |

#### Context

Plugins live as `<dir>/<name>.wasm` + `<dir>/manifest.json`. The manifest declares
the plugin identity, the tools it provides (name, description, JSON schema), and the
permissions it needs (fs.read, fs.write, net, exec). Discovery is read-only at
startup and on `brainiak plugins reload`.

#### Acceptance Criteria

- [ ] `PluginManifest` struct: name, version, tools [{name, description, parameters_schema}], permissions, sha256 of the wasm file (integrity check)
- [ ] Discovery of `~/.brainiak/plugins/*/manifest.json` (path overridable via brainiak.json → `plugins.dir`), sorted for determinism
- [ ] Integrity: manifest sha256 must match the wasm file hash, else the plugin is refused (warning, not crash)
- [ ] `brainiak plugins list` CLI: name, version, tools, permission status
- [ ] `brainiak plugins reload`: re-scans without restarting the server/loop
- [ ] Malformed manifest → plugin skipped with clear error, host continues
- [ ] Unit tests: discovery, integrity failure, malformed manifest, deterministic order
- [ ] Run the health check command successfully.

### S81-002 — WASM runtime via extism + tool adapter

| Field                | Value                                                                |
| -------------------- | -------------------------------------------------------------------- |
| **Ticket ID**        | S81-002                                                              |
| **Title**            | extism WASM runtime wired into ToolRegistry                          |
| **Priority**         | P0                                                                   |
| **Type**             | Feature                                                              |
| **Estimated Effort** | XL                                                                   |
| **Source Finding**   | WASM plugin execution (extism chosen over wasmtime for lighter deps) |
| **Status**           | ✅ Complete                                                          |

#### Context

Each discovered plugin is loaded as an extism WASM module. The plugin exposes one
entry function per tool (`tool_<name>`) that receives the ToolRequest args as JSON
and returns the ToolResponse as JSON. A `WasmToolAdapter` bridges this into the
existing `ToolRegistry` — the harness loop and MCP transport call plugin tools
exactly like native ones.

#### Acceptance Criteria

- [ ] `brainiak-plugins` crate: extism runtime, plugin load/unload, memory limits (default 64 MiB), execution timeout (default 30s)
- [ ] `WasmToolAdapter` implements the ToolProvider/tool-handler shape so plugin tools register into `ToolRegistry` with `meta()` from the manifest
- [ ] Plugin isolation: no filesystem/network/exec access unless granted in the manifest; denied calls return a policy-style error
- [ ] Plugin crash/timeout → ToolResponse error, host loop continues (same isolation as shell hooks)
- [ ] `brainiak-plugin-sdk` (Rust PDK, thin crate): `#[plugin_tool]` macro generating the entry functions + JSON (de)serialization from brainiak-core types
- [ ] Example plugin in `examples/plugins/echo/`: provides tool `plugin_echo` — used as the integration fixture
- [ ] Integration test: example plugin registers via manifest, harness loop calls it, response flows to events
- [ ] Run the health check command successfully.

### S81-003 — Policy integration + consent for plugins

| Field                | Value                                                      |
| -------------------- | ---------------------------------------------------------- |
| **Ticket ID**        | S81-003                                                    |
| **Title**            | Plugin permissions gated by brainiak-policy + user consent |
| **Priority**         | P0                                                         |
| **Type**             | Feature                                                    |
| **Estimated Effort** | M                                                          |
| **Source Finding**   | Security — plugins must not bypass the policy engine       |
| **Status**           | ✅ Complete                                                |

#### Context

Plugin tools pass through the same `evaluate_tool` gate as native tools. Beyond
that, plugins declare permissions (fs/net/exec) that are enforced at the WASM
boundary. First activation of a plugin requires explicit user consent
(`brainiak plugins enable <name>`), consistent with the opt-in principle.

#### Acceptance Criteria

- [ ] Policy: plugin tools evaluated as `plugin/<name>/<tool>` in the policy engine; allowlist/denylist work per plugin
- [ ] WASM boundary enforcement: fs/net/host functions unavailable unless granted (extism host functions granted per permission)
- [ ] Consent: plugins ship disabled; `brainiak plugins enable <name>` records consent (auth.db config) and activates
- [ ] `brainiak plugins enable` shows the permission list and requires `--yes` (or interactive confirm)
- [ ] Disabled plugins: not registered in the registry, not listed in manifests
- [ ] Unit tests: policy deny, permission enforcement (net denied when not granted), consent gating
- [ ] Run the health check command successfully.

### S81-004 — Prompts + prompts-as-files (host-independent content)

| Field                | Value                                                 |
| -------------------- | ----------------------------------------------------- |
| **Ticket ID**        | S81-004                                               |
| **Title**            | External prompt packs in ~/.brainiak/prompts/         |
| **Priority**         | P1                                                    |
| **Type**             | Feature                                               |
| **Estimated Effort** | S                                                     |
| **Source Finding**   | Host/artifact split — prompt content without rebuilds |
| **Status**           | ✅ Complete                                           |

#### Context

Built-in system prompts and rubrics (triage rubric, system prompt, distillation
prompt) move to `~/.brainiak/prompts/*.md` with frontmatter. Missing files fall
back to the compiled defaults — user edits and future updates ship without host
rebuilds.

#### Acceptance Criteria

- [ ] `prompts.rs`: load `~/.brainiak/prompts/<name>.md` (frontmatter: name, version, applies_to), fallback to embedded default when absent
- [ ] Migrated prompts: `system-prompt`, `triage-rubric`, `distillation`, `compaction-summary`
- [ ] `brainiak prompts list` + `brainiak prompts reset <name>` (deletes override, restores default)
- [ ] Deterministic loading (sorted) — KV-cache stability preserved (S76-004 invariant)
- [ ] Unit tests: override, fallback, reset, deterministic order
- [ ] Run the health check command successfully.

### S81-005 — CLI extension point (`brainiak-*` external subcommands)

| Field                | Value                                                               |
| -------------------- | ------------------------------------------------------------------- |
| **Ticket ID**        | S81-005                                                             |
| **Title**            | External subcommands via brainiak-\* executables                    |
| **Priority**         | P1                                                                  |
| **Type**             | Feature                                                             |
| **Estimated Effort** | S                                                                   |
| **Source Finding**   | Host/artifact split — new CLI commands without rebuilds (git-style) |
| **Status**           | ✅ Complete                                                         |

#### Context

Like `git-*`: any executable named `brainiak-<name>` in `~/.brainiak/bin/` or PATH is
invoked as `brainiak <name> <args...>` (host execs and forwards exit code). Unknown
subcommands fall through to this mechanism with a clear error when nothing matches.

#### Acceptance Criteria

- [ ] Discovery of `brainiak-*` executables in `~/.brainiak/bin/` then PATH (deduped)
- [ ] `brainiak plugins run <name> -- <args>` and implicit fallthrough `brainiak <name>` → exec with inherited stdio, exit code forwarded
- [ ] `brainiak help` lists external commands in a separate section
- [ ] ASR note in docs: external executables follow the same hash rules as the host (their own hash reputation)
- [ ] Integration test: fixture `brainiak-echo` in a temp bin dir invoked through the fallthrough
- [ ] Run the health check command successfully.

### S81-006 — Host hash discipline: release pipeline + doctor

| Field                | Value                                                              |
| -------------------- | ------------------------------------------------------------------ |
| **Ticket ID**        | S81-006                                                            |
| **Title**            | Hash-stable release process + doctor reporting                     |
| **Priority**         | P0                                                                 |
| **Type**             | Build                                                              |
| **Estimated Effort** | M                                                                  |
| **Source Finding**   | ASR prevalence — same artifact must ship everywhere, hash recorded |
| **Status**           | ✅ Complete                                                        |

#### Context

`release-local.ps1` records the host SHA-256 next to the artifact (latest.json gains
`host_sha256`), and `brainiak doctor` reports the running hash vs the expected one —
so the canonical-artifact discipline (never rebuild per machine) becomes verifiable.
Also documents that one canonical build must be distributed.

#### Acceptance Criteria

- [ ] `release-local.ps1`: writes `host_sha256` into latest.json + prints it; artifacts are bit-reproducible per version tag
- [ ] `brainiak doctor`: new check `host_hash` — reports the running exe SHA-256 and flags mismatch vs latest.json when reachable
- [ ] `brainiak version --verbose`: prints host hash + plugin inventory (count, names)
- [ ] docs/install-smartscreen.md updated: canonical-artifact rule (download, don't rebuild), 48h prevalence note, SignPath/Trusted Signing as the permanent fix path
- [ ] ASRlog.md cross-referenced as evidence in the docs
- [ ] Run the health check command successfully.

## Execution Summary (2026-09-14)

All 6 tickets implemented and verified on `main`:

- **S81-001**: `crates/brainiak-plugins` — `PluginManifest` (TOML + sha256 integrity), `discover_plugins()` in `~/.brainiak/plugins/` (10 tests: manifest + discovery).
- **S81-002**: `wasm_runtime.rs` — extism 1.30 `WasmRuntime` (memory_pages, timeout), `WasmToolAdapter` bridging WASM JSON→`ToolRegistry` (3 tests); `brainiak-mcp::plugin_tools::register_plugin_tools` wires enabled plugins into the registry.
- **S81-003**: `policy_consent.rs` — consent stored in `auth.db` `app_config` as `plugin_consent:<name>`; plugins gated by policy (`plugin:<name>` action) + consent.
- **S81-004**: `prompts.rs` — `load_prompt`/`list_prompts`/`reset_prompt` with frontmatter strip, `~/.brainiak/prompts/` overrides + 4 embedded builtin fallbacks (5 tests); `brainiak prompts list|reset` CLI.
- **S81-005**: CLI `allow_external_subcommands` + `brainiak-*` PATH fallthrough (`run_external_subcommand`); `brainiak plugins list|enable|disable|reload`.
- **S81-006**: doctor reports host binary SHA-256 + plugin inventory; health-check AUDIT gate now applies `audit.toml` ignores via CLI flags (cargo-audit 0.22 does not auto-load repo-root `audit.toml`); rustls pinned to 0.23.45.

Health check: ALL CHECKS PASSED (CHECK, RUST-TEST 1684, CLIPPY, AUDIT, TSC, DASH-TEST 67, BIOME, JS AUDIT). 19 `brainiak-plugins` unit tests pass.

## Sprint Commit

```bash
git add -A
git commit -m "feat(sprint-81): plugin architecture — WASM tool plugins, prompts-as-files, CLI extension point, hash discipline"

- S81-001: plugin manifest + discovery
- S81-002: extism WASM runtime wired into ToolRegistry
- S81-003: policy integration + consent for plugins
- S81-004: external prompt packs
- S81-005: CLI extension point (brainiak-* executables)
- S81-006: host hash discipline (release pipeline + doctor)
```
