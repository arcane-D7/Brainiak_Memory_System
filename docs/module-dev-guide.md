# Brainiak Module Developer Guide

Build an installable Brainiak module in under 10 minutes. Modules are
`wasm32-wasip1` guests on the extism runtime; the host loads them from
`~/.brainiak/` (see [plugin-abi.md](plugin-abi.md)).

## 1. Scaffold

```bash
brainiak modules new my-module
cd my-module
```

The scaffold is a standalone Cargo workspace with:

- `Cargo.toml` — `crate-type = ["cdylib"]`, depends on `brainiak-pdk`
- `src/lib.rs` — one example tool (`tool_echo`) exporting the pdk entry
- `manifest.json` — tool list, permissions, execution mode (`wasm`)

## 2. Define tools

Each tool is an exported `tool_<name>` function. Use the pdk's
`ToolContext` to read the request and the permission-scoped host functions
to touch the world:

```rust
use brainiak_pdk::hostfn;
use brainiak_pdk::ToolContext;
use serde_json::Value;

#[unsafe(no_mangle)]
pub extern "C" fn tool_my_lookup() -> i32 {
    let req = extism_pdk::input::<Value>().unwrap_or_default();
    let ctx = ToolContext::from_request(&req);
    let path = req.pointer("/args/path").and_then(|v| v.as_str()).unwrap_or("");
    match hostfn::fs_read(&ctx, path) {
        Ok(bytes) => {
            let out = brainiak_pdk::ToolOutput::success(
                serde_json::json!({ "content": String::from_utf8_lossy(&bytes) })
            );
            extism_pdk::output(&out).map(|_| 0).unwrap_or(1)
        }
        Err(e) => {
            let out = brainiak_pdk::ToolOutput::failure(&e.to_string());
            extism_pdk::output(&out).map(|_| 0).unwrap_or(1)
        }
    }
}
```

### Permissions

Declare the minimum in `manifest.json`:

| Permission | Grants |
| ---------- | ------ |
| `fs_read` | `host_fs_read` (workspace-rooted, `..` rejected) |
| `fs_write` | `host_fs_write` |
| `net` | `host_http_fetch` (host allowlist, redirects re-gated) |
| `exec` | `host_exec` (policy allowlist, host-side) |
| `storage` | `host_storage_query` (read-only SELECT, table allowlist) |

The SDK denies undeclared use at runtime; the host enforces the same
boundary independently (defense in depth).

## 3. Build + test

```bash
rustup target add wasm32-wasip1
cargo build --target wasm32-wasip1 --release
# artifact: target/wasm32-wasip1/release/my_module.wasm
```

Conformance-test your module through the real host runtime before
publishing (see `crates/brainiak-plugins/tests/s83_module_conformance.rs`
for the harness pattern: build the wasm, load via `WasmRuntime`, execute
every tool, assert the ToolOutput envelope).

## 4. Install locally

```bash
brainiak modules install     # packages builtin manifests
cp manifest.json ~/.brainiak/modules/tools/my-module/
cp target/wasm32-wasip1/release/my_module.wasm ~/.brainiak/modules/tools/my-module/module.wasm
brainiak plugins list
```

## 5. Publish

Open a PR to the Brainiak registry with your module under the registry
layout. The CI pipeline (`.github/workflows/publish-modules.yml`) builds,
hashes (sha256 into `manifest.json`), signs, and attaches artifacts to the
release; `brainiak modules install --registry <url> --module my-module`
then installs it after verification. Users consent on first install and
again on major-version updates.
