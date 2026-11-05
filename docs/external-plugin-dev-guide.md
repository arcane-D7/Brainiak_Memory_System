# External Plugin Developer Guide (S89-005)

Build and publish a Brainiak plugin as a third-party developer. This guide
covers the PDK workflow, trust tiers, the consent model, and publishing to
the community registry.

For official plugin development (internal to the Brainiak project), see the
private `brainiak-official-plugins` repository README instead.

## Prerequisites

- Rust toolchain (stable)
- `wasm32-wasip1` target: `rustup target add wasm32-wasip1`
- Brainiak CLI installed (`brainiak --version`)
- (Optional) `minisign` for signing your plugin before publishing

## 1. Scaffold a new plugin

```bash
brainiak modules new my-awesome-plugin
cd my-awesome-plugin
```

This creates a Cargo workspace with:
- `Cargo.toml` — `crate-type = ["cdylib"]`, depends on `brainiak-pdk`
- `src/lib.rs` — example tool using the PDK
- `manifest.json` — tool declarations, permissions, execution mode

## 2. Understand the PDK

The `brainiak-pdk` crate provides:

- **`ToolContext`** — parsed request context including caller identity and
  permission scope.
- **`hostfn::*`** — permission-gated host functions (`fs_read`, `fs_write`,
  `http_fetch`, `exec`, `storage_query`). Calling a host function not listed
  in your manifest's `permissions` returns a policy error at runtime.
- **`ToolOutput`** — standardized success/failure envelope. Always return
  through this type so the host can render errors consistently.

See the [module developer guide](module-dev-guide.md) for a complete tool
implementation example.

## 3. Declare permissions minimally

Your `manifest.json` `permissions` array determines what the user must
consent to. Request only what you need:

| Permission | Use case | User-visible impact |
|---|---|---|
| `fs_read` | Read files in the workspace | Low risk; scoped to workspace root |
| `fs_write` | Write files in the workspace | Medium risk; scoped to workspace root |
| `net` | HTTP requests to external services | High visibility; host allowlist applies |
| `exec` | Run local binaries | Highest risk; policy allowlist enforced |
| `storage` | Query the host SQLite database | Read-only; table allowlist enforced |

Undeclared permissions are denied at runtime by both the SDK and the host
(defense in depth). Over-declaring triggers additional consent friction
during install.

## 4. Build and test locally

```bash
cargo build --target wasm32-wasip1 --release
# Artifact: target/wasm32-wasip1/release/my_awesome_plugin.wasm

# Install locally for testing
cp manifest.json ~/.brainiak/modules/tools/my-awesome-plugin/
cp target/wasm32-wasip1/release/my_awesome_plugin.wasm \
  ~/.brainiak/modules/tools/my-awesome-plugin/module.wasm
brainiak modules list
```

Run conformance tests against the real host runtime before publishing. See
`crates/brainiak-plugins/tests/s83_module_conformance.rs` for the harness
pattern.

## 5. Sign your plugin (recommended)

Signed plugins receive the **verified** trust tier (if your publisher
identity is attested in the registry) or at minimum avoid the unverified
consent friction. Unsigned plugins are classified as **unverified**.

```bash
# Generate your own minisign keypair (one-time)
minisign -G -p my-plugin.pub -s my-plugin.key

# Sign your wasm artifact
minisign -S -m target/wasm32-wasip1/release/my_awesome_plugin.wasm \
  -s my-plugin.key

# Verify
minisign -V -m target/wasm32-wasip1/release/my_awesome_plugin.wasm \
  -P my-plugin.pub \
  -x target/wasm32-wasip1/release/my_awesome_plugin.wasm.minisig
```

Include the `.minisig` sidecar and your public key in your registry PR.

## 6. Publish to the community registry

The community registry accepts plugins via pull request:

1. Fork the community registry repository.
2. Add your module under `modules/<kind>/<name>/` with:
   - `manifest.json` (with `sha256` field populated)
   - `module.wasm`
   - `module.wasm.minisig` (if signed)
   - `publisher.pub` (your minisign public key, if signed)
3. Open a PR. CI validates the manifest schema, verifies the SHA-256,
   checks the signature (if present), and runs the conformance suite.
4. After merge, your plugin appears in the community registry index and
   is installable via `brainiak modules install --module <name>`.

### Verification path

To reach the **verified** tier (instead of unverified):

1. Sign your plugin with a stable keypair.
2. Attest your publisher identity in the registry PR (link to a GitHub org,
   website, or Keybase proof).
3. A maintainer reviews the attestation and adds your public key to the
   verified publishers list.
4. Subsequent releases signed with the same key are automatically classified
   as **verified**.

## 7. Trust tiers and consent

Users see different consent flows depending on your plugin's tier:

- **Official**: signed by the Brainiak release key. Standard install consent.
- **Verified**: signed by an attested third-party key. Publisher info shown
  alongside standard consent.
- **Unverified**: unsigned or unknown signer. Users must:
  1. Review every requested permission on a full-screen review page.
  2. Type the plugin name to confirm installation.
  3. See a first-run banner in the UI reminding them the plugin is unverified.

The sandbox enforces permission boundaries at runtime for all tiers. The
trust tier controls the human consent layer, not the security boundary.

## 8. Versioning and updates

- Follow semver. Major version bumps require fresh user consent.
- Pin `abi_version` to the host ABI your plugin targets (currently `1`).
- The host refuses to load plugins with `abi_version > HOST_ABI_VERSION`.
- Update your registry entry by opening a new PR with the updated artifacts.

## Related documentation

- [Module developer guide](module-dev-guide.md) — PDK reference and tool examples
- [Repo split guide](repo-split-guide.md) — how official and community registries relate
- [Plugin ABI v1](plugin-abi.md) — frozen ABI contract
- [Trust tiers implementation](../sprint-planning/sprint-89-p1-hermes-ui-official-plugins/sprint.md#s89-003)
