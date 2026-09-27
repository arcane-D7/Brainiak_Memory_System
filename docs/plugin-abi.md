# Brainiak Plugin ABI v1

Status: **Frozen** (S82-001). Any change to this document requires a major
ABI version bump and a host release.

## 1. Philosophy

The Brainiak host (`brainiak`, `brainiak-desktop`) is a **minimal, fixed-hash
shell**. All functionality — tools, domain services, UI pages, prompts,
skills, providers, CLI subcommands — ships as **installable modules** loaded
from `~/.brainiak/` at runtime. The host changes only when the ABI itself
changes.

## 2. Host-resident components (the "trust anchor")

Only these remain compiled into the host:

| Component | Crate | Reason |
| --------- | ----- | ------ |
| Plugin loader + WASM runtime | `brainiak-plugins` | Executes module boundary |
| Policy engine | `brainiak-policy` | Gate for every module action |
| Consent store | `brainiak-auth` | User approval for module install/use |
| Storage (SQLite) | `brainiak-storage` | Trust root for keys, sessions, config |
| Core types | `brainiak-core` | Shared error/tool contracts |
| REST API surface | `brainiak-api` | IPC bridge for dashboards/extensions |
| Harness loop | `brainiak-harness` | The agentic kernel (loads skills from packs) |
| MCP loader | `brainiak-mcp` (loader only) | Binds module tools into the registry |

Everything else must be an external module. A CI guard
(`scripts/check-host-boundary.ps1`, wired as the `BOUNDARY` health-check
gate) fails if any other workspace crate is linked into host binaries.

## 3. ABI surface

### 3.1 Host functions (WASM plugins)

| Host fn | Permission | Signature (simplified) |
| ------- | ---------- | ---------------------- |
| `host/fs_read(path) -> bytes` | `fs_read` | paths under allowed roots only |
| `host/fs_write(path, bytes)` | `fs_write` | paths under allowed roots only |
| `host/http(request) -> response` | `net` | policy-filtered egress |
| `host/exec(argv[]) -> exit+out` | `exec` | allowlisted binaries only |
| `host/storage_query(sql, params) -> rows` | — | read-only, parameterized, against host SQLite |

Plugins call host functions via the extism PDK. A plugin may only invoke
host functions matching its declared `permissions`.

### 3.2 Plugin manifest v1 (`manifest.json`)

```jsonc
{
  "name": "retrieval",              // 1-64 chars [A-Za-z0-9_-]
  "version": "1.0.0",               // semver
  "abi_version": 1,                 // must be <= HOST_ABI_VERSION
  "description": "",
  "kind": "tool",                   // tool | service | ui | driver | pack
  "tools": [ { "name": "retrieval.query", "description": "", "parameters": {} } ],
  "permissions": ["fs_read", "net"],
  "views": [],                      // see 3.3 (kind: ui or tool+ui)
  "sha256": "<hex of sibling .wasm>"
}
```

### 3.3 UI view schema v2 (`ui.views[]`, S88-001)

v2 extends v1 with navigation composition, data bindings, actions, and
theme tokens. v1 views (single panel) still render under v2 (migration).

| Field | Type | Notes |
| ----- | ---- | ----- |
| `id` | string | unique per plugin, `[A-Za-z0-9_-]` |
| `title` | string \| `{en, pt-BR}` | shown in shell navigation (i18n keys resolved by host) |
| `route` | string | `/plugin/<name>/<id>` |
| `kind` | `declarative` \| `webview` | declarative = JSON panel schema; webview = sandboxed webview |
| `entry` | string | declarative: JSON file name; webview: local path or `https://` URL |
| `permissions` | array | host APIs the view may call (default: none) |
| `nav` (v2) | `{section, icon, order}` | sidebar section contribution |
| `pages` (v2) | `[{route, panels[]}]` | multi-panel page composition |
| `bindings` (v2) | `[{endpoint, method, scope}]` | REST bindings via shell IPC (auth attached, consent per scope) |
| `actions` (v2) | `[{id, label, endpoint, method}]` | buttons/forms posting back via IPC |
| `theme` (v2) | `{tokens}` | theme token overrides (Hermes dark/light) |

Shell slots: `rail` (navigation), `topbar` (status), `content` (page),
`palette` (command contributions). Declarative panels: `stat | table |
list | text | chart | form`. Webviews: sandboxed local path or https,
CSP-restrictive, path-traversal rejected.

Views are **not** WASM (no DOM in extism). Every view install and every view
API call is consent-gated like tool plugins.

### 3.3.1 Plugin lifecycle and trust contract

The host records an explicit lifecycle for every installed plugin:

```text
discovered -> installed -> enabled <-> disabled -> uninstalled
                 |
                 v
               updating -> enabled
                 |           |
                 v           v
               crashed -> rolled_back -> enabled
```

An `Unverified` plugin cannot enter `enabled` without typed consent. Updates
retain the previous version until readiness succeeds; a crash during update or
activation transitions to `rolled_back` and restores the previous version.
Invalid transitions, ABI versions newer than the host, failed SHA-256 checks,
revoked publishers, and undeclared permissions fail closed. The executable
state machine is implemented by `brainiak_plugins::lifecycle` and is covered
by unit tests for consent, update/crash/rollback, and invalid transitions.

#### Drop-in UI contract (implemented S94-010)

The host owns the design system (shadcn/ui + Tailwind + the Hermes OKLCH
tokens). Plugin views are **consumers**, not UI-kit authors:

| Rule | Detail |
| ---- | ------ |
| **Panels render on host primitives** | `DeclarativeViewRenderer` composes `ui/card`, `ui/table`, `ui/button`, `ui/skeleton` — a plugin page looks native with no bundled CSS |
| **Theme overrides are scoped** | `theme.tokens` is applied as inline CSS custom properties **on the view root only**; it cannot leak to other surfaces. Example: `{"--primary": "oklch(70% 0.15 300)"}` recolors that plugin's accent |
| **Theme override is consent-gated** | The same `checkConsent(viewId, endpoint)` gate that protects bindings also protects token overrides |
| **Allowed styling surface** | A plugin may restyle its own view subtree (tokens + the primitives' `className`). It may **not** target global selectors, `:root`, `body`, or other views |
| **Webviews get no tokens by default** | Sandboxed webviews must request the token bridge explicitly (consent); otherwise they render with browser defaults |
| **Panel kinds** | `stat` → typography; `table` → `ui/table`; `list` → `<ul>`; `text`/`form`/`chart` → host primitives (chart pending S89) |

A fixture plugin demonstrating a declarative page + accent override lives under
`crates/brainiak-plugins/fixtures/ui-theme-demo/` and renders through the view
host in dev (`/dev/gallery` → plugin section, or the plugin's `route`).

### 3.4 Provider driver manifest v1 (`drivers/<name>/manifest.json`)

```jsonc
{
  "provider_id": "anthropic",
  "driver_version": "1.0.0",
  "abi_version": 1,
  "models": [ { "id": "...", "context_window": 200000, "max_output": 32768 } ],
  "capabilities": { "thinking": true, "tools": true, "vision": true }
}
```

### 3.5 CLI subcommand modules

Binaries named `brainiak-<subcommand>` on `PATH` are invoked transparently by
the host CLI (S81 external-subcommand fallthrough). Each must support:
`--version` and `manifest` (prints name/version/abi_version JSON).

## 4. Versioning policy

- `HOST_ABI_VERSION` is a constant in `brainiak-plugins`.
- Modules declare `abi_version`; the loader rejects `abi_version > HOST_ABI_VERSION`.
- Additive changes (new optional manifest fields, new host functions behind
  permissions) bump `HOST_ABI_VERSION` minorly and remain backward compatible.
- Breaking changes (removing/altering host functions, manifest semantics) bump
  the major and require coordinated host + module releases.

## 5. Install locations

| Module kind | Path |
| ----------- | ---- |
| Tool/service plugins (wasm) | `~/.brainiak/plugins/` |
| UI view extensions | `~/.brainiak/views/` (or plugin dir) |
| Prompt packs | `~/.brainiak/prompts/` |
| Skill packs | `~/.brainiak/skills/` |
| Provider drivers | `~/.brainiak/drivers/<name>/` |
| CLI subcommand binaries | on `PATH` (`brainiak-*`) |
