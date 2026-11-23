# Empty-Shell Proof — S90-004

Status: **PASSED** (2026-11-23): the base hash-freeze proof and the extended proof were both re-executed on this build. The extended proof is backed by structured module provenance (`source: "module"`, `module: "core-search"`, probe exit 0), not by a substring match over probe output.

## What this proof covers

The empty-shell proof validates the core architectural contract of Brainiak:
the host binary (`brainiak`) is a **fixed-hash shell** whose SHA-256 remains
byte-identical across a full module upgrade cycle. Specifically:

1. Build the host binary and record its SHA-256.
2. Install it in a clean environment (WSL Ubuntu-24.04).
3. Install all official modules from the registry.
4. Bump a module version (util-common), rebuild the registry, and update.
5. Re-verify the host binary SHA-256 is identical.

A passing proof confirms that module upgrades never trigger host recompilation
or relinking — the host loads modules at runtime via the frozen ABI (see
[plugin-abi.md](plugin-abi.md)).

## What this proof does NOT cover

- **UI view modules**: declarative JSON and webview assets are not WASM and
  have no impact on the host binary. They are installed separately and are
  outside the scope of this hash-freeze proof.
- **Provider drivers**: driver binaries are external processes resolved via
  `ProcessDriver::resolve`; they are not linked into the host.
- **CLI subcommand binaries** (`brainiak-*`): these are separate binaries on
  PATH, not part of the host hash.
- **Desktop shell** (`brainiak-desktop`): this proof covers only the CLI host.
  Desktop hash freeze is a separate validation item.
- **Module functionality**: the proof verifies hash stability, not that
  upgraded modules work correctly. Functional validation belongs to golden
  tests and integration suites.

## Previous blocker (resolved 2026-11-06)

The 2026-11-06 blocker recorded here was a build problem, not a proof problem:
`apps/cli` was mid-refactor (S90-003 wave 2), so no profile that enables the
`modules` subcommand compiled. `core` compiled but lacks module management;
`memory` and `full` failed on `dispatch_to_module` (missing `#[cfg]` gate) and
on missing `create_client` / `validate_provider_config` in
`commands/model.rs`.

That blocker is closed: commit `9c162a6` includes the WSL toolchain repair and
the base proof has since run end to end with `profile: full`
(`clean-install-output/empty-shell-proof.json`, 2026-11-06T07:07:19Z). The
module management path is exercised by that run (67 installed artifacts,
recorded in `clean-install-output/modules-update.log`).

## Evidence format

When the proof passes, the evidence JSON contains:

```json
{
  "timestamp": "2026-11-06T...",
  "proof_passed": true,
  "host_hash_before": "<sha256>",
  "host_hash_after": "<sha256>",
  "host_size_before": 0,
  "host_size_after": 0,
  "profile": "full",
  "modules_upgraded": ["util-common"],
  "util_common_version_before": "0.3.1",
  "util_common_version_after": "0.3.2",
  "modules_initial": [...],
  "modules_after": [...]
}
```

## Extended Proof — S106-005

The extended empty-shell proof (`scripts/empty-shell-proof-ext.sh`) builds on
the base hash-freeze proof by additionally verifying that **tool execution
flows through the updated module**, not just that the host binary is unchanged.

### What the extended proof adds

After the base proof passes (host hash identical before/after module upgrade),
the extended script probes `brainiak tools dispatch --module core-search --tool
memory-search` to confirm the WASM module executes. A passing extended proof
means:

1. Host binary SHA-256 is frozen across module upgrades (base proof).
2. Tool dispatch routes through the installed WASM module (not native fallback).
3. The module's output is distinguishable from native execution.

### Current status (2026-11-23)

**Base proof: PASSED, re-executed on this build.** Host hash `7095a902...`
identical before and after the module upgrade cycle, `profile: full`,
`util-common` 0.3.1 to 0.3.2 (`clean-install-output/empty-shell-proof.json`,
2026-11-23T01:07:42Z, host size 48,493,056 bytes). The run restored all 78
files of the plugins repo byte-identical afterwards, so the proof no longer
leaves version bumps behind. The earlier hash `fbfb5bd3...` belongs to the
2026-11-06 build; the 2026-11-06 artefact is kept only as history.

**Extended proof: VALID, re-executed 2026-11-23.** The probe is now a real
subcommand with a machine-readable answer: `brainiak memory search --workspace
default --query ... --limit 1 --json` prints `{tool, module, source, output}`.
`clean-install-output/empty-shell-proof-ext.json` records
`extended_proof_passed: true`, `module_execution_verified: true`,
`provenance_field: "module"`, `observed_module: "core-search"`, probe exit code
0, the argv used and the sha256 of the probe output. The script accepts the
proof only on exit 0 plus a provenance field that names the expected module;
an error, a usage message, non-JSON output or a missing field all fail closed.

The 2026-11-06 artefact was a false positive: the probe called
`brainiak tools dispatch`, which is not a CLI subcommand, and the grep over
`module|wasm|plugin|dispatch` matched the word `modules` in the subcommand list
of the resulting usage error. The rewritten script has a self-test
(`scripts/proof-harness-selftest.sh`, 35 assertions) that reproduces that exact
error text and asserts the verdict stays false.

Two product defects surfaced while making the probe honest: the CLI requested
tool names no module exposes (`memory.search` instead of
`search_workspace_memory`) and core-search queried a table named `episodes`
that the host schema never had. Both are fixed (CLI in this repository,
module in brainiak-official-plugins `81f9225`, tag `v0.3.2`).

**Still open in core-search:** `index_files` and `symbols` have no SQLite table
in the host at all, so `search_workspace` and `search_symbols` cannot succeed
against a real database until those paths move to a host function or to tables
the host actually creates.

### S106-005 Implementation Status (2026-11-06)

**Schema gap FIXED**: `apps/memory/src/main.rs` migration now includes
`embedding BLOB` and `embedding_model TEXT` columns on `memory_raw_events`,
`memory_episodes`, and `memory_facts` tables, aligned with
`crates/brainiak-memory/src/lib.rs` TEST_SCHEMA and the
`store_episode_embedding` / `store_fact_embedding` write paths.

**Governance CLI surface ADDED**: Two new subcommands on `brainiak-memory`:
- `dedup --workspace <id> [--threshold <f32>] [--dry-run]` — invokes
  `find_duplicate_facts_semantic` with optional semantic threshold; falls
  back to exact-text matching when no embedding provider is configured.
- `retention --workspace <id> --days <u32> [--dry-run]` — invokes
  `apply_retention_policy` to consolidate episodes older than N days into
  a summary fact and remove them.

Both commands use a new `SqliteMemoryStore` implementation of the domain
`MemoryStore` trait, wiring governance through the standalone CLI without
requiring the host gateway.

**E2E standalone re-execution: artefact NOT CONFORMING (2026-11-22)**. The
file `clean-install-output/s106-005/e2e-result.json` holds only
`{"timestamp":"2026-11-06T00:28:56Z","failed":0}` (48 bytes), while the
harness in the same directory, `clean-install-output/s106-005/run_e2e.sh:65-95`,
writes a 12-key record (init_output, token_present, fact_alpha, episode_alpha,
fact_beta, search_alpha, search_beta, stats_alpha, stats_beta,
governance_cli_probe). The artefact cannot be attributed to that harness and
does not prove the run. E2E stays unverified until it is re-executed on this
machine with the full record kept.

## Files

- Base script: `scripts/empty-shell-proof.sh`
- Extended script: `scripts/empty-shell-proof-ext.sh`
- This doc: `docs/empty-shell-proof.md`
- E2E evidence: `clean-install-output/s106-005/e2e-result.json`
- Output dir: `clean-install-output/` (gitignored)
- Registry: `brainiak-official-plugins/registry-out/`