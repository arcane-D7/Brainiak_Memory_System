# Empty-Shell Proof — S90-004

Status: **BLOCKED** (2026-11-06) — host CLI does not compile with any profile that includes the `modules` subcommand.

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

## Current blocker (2026-11-06)

The `apps/cli` crate is in an intermediate refactor state (S90-003 wave 2,
being worked on by a parallel agent). Three compilation errors prevent building
with any profile that enables the `modules` subcommand:

| Profile | Compiles? | `modules` subcommand available? | Blocker |
|---------|-----------|----------------------------------|---------|
| `core`  | ✅ Yes    | ❌ No (gated by `feature = "full"`) | Cannot install/update modules |
| `memory`| ❌ No     | ❌ N/A                           | `dispatch_to_module` called without `#[cfg]` gate |
| `full`  | ❌ No     | ❌ N/A                           | `create_client`, `validate_provider_config` missing in `commands/model.rs` |

The `modules` subcommand is gated by `#[cfg(feature = "full")]` in
`apps/cli/src/main.rs:309`. The `core` profile compiles cleanly but lacks
module management entirely. The `memory` and `full` profiles fail due to
in-progress refactoring in `apps/cli` (outside this subagent's scope).

### Resolution path

Once the parallel agent completes S90-003 and `apps/cli` compiles with
`--features full`, re-run:

```bash
BRAINIAK_BUILD_PROFILE=full bash scripts/empty-shell-proof.sh
```

The script (`scripts/empty-shell-proof.sh`) is complete and ready. It handles:
- Linker override for WSL (system gcc instead of CI-only `/opt/data/home/.local/ldtools/gcc-lld`)
- Clean-state setup and teardown
- Registry bump (util-common patch version) and rebuild
- Structured JSON evidence output to `clean-install-output/empty-shell-proof.json`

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

## Files

- Script: `scripts/empty-shell-proof.sh`
- This doc: `docs/empty-shell-proof.md`
- Output dir: `clean-install-output/` (gitignored)
- Registry: `brainiak-official-plugins/registry-out/`