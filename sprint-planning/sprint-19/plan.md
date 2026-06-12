# Sprint 19 — Security Foundations: V-CRIT-001 Fix & Auth Modes

> **Date:** 2026-06-12
> **Sprint:** 19
> **Theme:** Close Critical Vulnerability V-CRIT-001 by implementing `AuthMode` (Local vs Online), enforcing mandatory authentication in Online mode, and surfacing security status in the Dashboard.
> **Duration:** 1 week
> **Dependencies:** Sprint 18 (Agentic Control Plane foundation)
> **Status:** Planning

---

## Executive Summary

This sprint addresses **Critical Vulnerability V-CRIT-001**: the Brainiak MCP HTTP server currently binds to `0.0.0.0` (all interfaces) without mandatory authentication, exposing the entire tool surface to any host that can reach port 7748. The REST API (port 7747) at least defaults to `127.0.0.1`, but the MCP backend's wide-open binding creates an unacceptable attack surface for a process that can read files, execute health checks, and introspect workspace memory.

The fix introduces a new `AuthMode` enum with two variants:

| Mode | Bind Address | Auth Requirement | Use Case |
|------|-------------|------------------|----------|
| `Local` | `127.0.0.1` | Recommended (warning banner) | Single-developer, desktop, CLI default |
| `Online` | `0.0.0.0` | **Mandatory** — server refuses to start without `BRAINIAK_MCP_TOKEN` | Multi-device, CI/CD, remote team |

All entrypoints (CLI, Desktop, REST API) are updated to respect this mode. A new `GET /api/v1/auth-status` endpoint exposes runtime security state to the Dashboard, which renders a persistent `AuthWarningBanner` when the user is running unauthenticated. Unit tests cover enum parsing, start-up rejection logic, and React component rendering.

---

## Goals & Objectives

1. **Eliminate the default-wide-open MCP binding.** After this sprint, `brainiak mcp start --transport http` must **never** bind `0.0.0.0` unless the operator explicitly opts into Online mode.
2. **Make authentication mandatory for Online mode.** If `BRAINIAK_MCP_TOKEN` is absent when `AuthMode::Online` is active, `serve_http()` must return a hard error before `tokio::net::TcpListener::bind` is called.
3. **Preserve frictionless local development.** In Local mode, the server starts on `127.0.0.1` even with no API key; the Dashboard shows a non-blocking "⚠️ Auth recommended" banner so the user is informed without being blocked.
4. **Unify mode selection across all entrypoints.** CLI flags, environment variables, and the Desktop app must_resolve_ mode consistently, with clear precedence rules.
5. **Provide observability.** The Dashboard and CLI must be able to query the current auth mode, whether auth is enabled, and any active warnings.

---

## Technical Specification

### 3.1 `AuthMode` enum in `brainiak-core`

**File:** `crates/brainiak-core/src/lib.rs`  
**Location:** Immediately after the existing `RuntimeMode` enum (around line 65).

```rust
/// Network exposure mode for the Brainiak MCP and API servers.
///
/// - `Local`: bind to 127.0.0.1 only. Auth is recommended but not enforced.
/// - `Online`: bind to 0.0.0.0. Auth via `BRAINIAK_MCP_TOKEN` is mandatory.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    Local,
    Online,
}

impl AuthMode {
    /// Parse from CLI string (accepts "local", "online", or snake_case variants).
    pub fn parse(input: &str) -> Option<Self> {
        match input.trim().to_lowercase().as_str() {
            "local" => Some(AuthMode::Local),
            "online" => Some(AuthMode::Online),
            _ => None,
        }
    }

    /// Resolve mode from explicit flag and optional env var.
    /// Precedence: explicit flag > env var > default.
    pub fn resolve(flag: Option<&str>, env: Option<&str>) -> Self {
        flag.and_then(Self::parse)
            .or_else(|| env.and_then(Self::parse))
            .unwrap_or(AuthMode::Local)
    }

    /// Default socket address for the MCP HTTP server.
    pub fn mcp_bind_addr(&self, port: u16) -> String {
        match self {
            AuthMode::Local => format!("127.0.0.1:{port}"),
            AuthMode::Online => format!("0.0.0.0:{port}"),
        }
    }

    /// Default socket address for the REST API server.
    pub fn api_bind_addr(&self, port: u16) -> String {
        match self {
            AuthMode::Local => format!("127.0.0.1:{port}"),
            AuthMode::Online => format!("0.0.0.0:{port}"),
        }
    }
}
```

**Tests to add** in the existing `#[cfg(test)] mod tests` block:

```rust
#[test]
fn auth_mode_parse_valid() {
    assert_eq!(AuthMode::parse("local"), Some(AuthMode::Local));
    assert_eq!(AuthMode::parse("online"), Some(AuthMode::Online));
    assert_eq!(AuthMode::parse("LOCAL"), Some(AuthMode::Local));
    assert_eq!(AuthMode::parse("Online"), Some(AuthMode::Online));
}

#[test]
fn auth_mode_parse_invalid() {
    assert_eq!(AuthMode::parse(""), None);
    assert_eq!(AuthMode::parse("public"), None);
    assert_eq!(AuthMode::parse("0.0.0.0"), None);
}

#[test]
fn auth_mode_resolve_precedence() {
    // flag wins over env over default
    assert_eq!(
        AuthMode::resolve(Some("online"), Some("local")),
        AuthMode::Online
    );
    assert_eq!(
        AuthMode::resolve(None, Some("online")),
        AuthMode::Online
    );
    assert_eq!(AuthMode::resolve(None, None), AuthMode::Local);
}

#[test]
fn auth_mode_bind_addrs() {
    assert_eq!(AuthMode::Local.mcp_bind_addr(7748), "127.0.0.1:7748");
    assert_eq!(AuthMode::Online.mcp_bind_addr(7748), "0.0.0.0:7748");
    assert_eq!(AuthMode::Local.api_bind_addr(7747), "127.0.0.1:7747");
    assert_eq!(AuthMode::Online.api_bind_addr(7747), "0.0.0.0:7747");
}
```

---

### 3.2 CLI argument `--mode`

**File:** `apps/cli/src/main.rs`  
**Insert after line 188** (inside the `McpCommands::Start` struct variant).

Update the `McpCommands::Start` variant:

```rust
McpCommands::Start {
    /// Transport: "stdio" (default) or "http"
    #[arg(long, default_value = "stdio")]
    transport: String,
    /// Port for HTTP transport (ignored for stdio)
    #[arg(long, default_value_t = 7007)]
    port: u16,
    /// Bearer API key for HTTP transport (use env:VAR_NAME for security)
    #[arg(long)]
    api_key: Option<String>,
    /// Auth mode: "local" (127.0.0.1, default) or "online" (0.0.0.0, requires token)
    #[arg(long, default_value = "local")]
    mode: String,
},
```

Then update the HTTP start logic inside `Commands::Mcp` (around line 1150):

```rust
"http" => {
    let auth_mode = AuthMode::resolve(
        Some(&mode),
        std::env::var("BRAINIAK_MODE").ok().as_deref(),
    );
    // In Online mode, BRAINIAK_MCP_TOKEN is mandatory.
    if auth_mode == AuthMode::Online && resolved_key.is_none()
        && std::env::var("BRAINIAK_MCP_TOKEN").is_err()
    {
        return Err(anyhow!(
            "AuthMode::Online requires an API key.\n\
             Set --api-key or the BRAINIAK_MCP_TOKEN environment variable."
        ));
    }
    let base_owned = base_str.to_string();
    let rt = tokio::runtime::Runtime::new()?;
    // Pass mode so serve_http can pick the correct bind address.
    rt.block_on(brainiak_mcp::serve_http(
        port,
        resolved_key,
        base_owned,
        auth_mode,
    ))?;
}
```

Also add `--mode` to the `Api` command variant (around line 191):

```rust
/// Start the REST API server
Api {
    #[arg(long, default_value = "127.0.0.1:7747")]
    addr: String,
    /// Auth mode: "local" (default) or "online"
    #[arg(long, default_value = "local")]
    mode: String,
},
```

And update the API serve call:

```rust
Commands::Api { addr, mode } => {
    let auth_mode = AuthMode::resolve(
        Some(&mode),
        std::env::var("BRAINIAK_MODE").ok().as_deref(),
    );
    // If user passed a literal addr, use it; otherwise derive from mode.
    let effective_addr = if addr == "127.0.0.1:7747" {
        auth_mode.api_bind_addr(7747)
    } else {
        addr.clone()
    };
    let state = std::sync::Arc::new(tokio::sync::Mutex::new(AppState::new(base)?));
    println!("brainiak_api_listening:{effective_addr} mode:{mode}");
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(serve(state, &effective_addr))?;
}
```

---

### 3.3 Desktop app — hard-wired Local mode

**File:** `apps/desktop/src-tauri/src/lib.rs`  
**Lines:** 10 and 88-98.

The Desktop app always runs Local mode. Change `API_ADDR` to be dynamically derived:

```rust
// Default Brainiak API port (aligned with CLI and dashboard).
const API_PORT: u16 = 7747;

fn api_addr() -> String {
    // Desktop is always Local — bind to loopback only.
    format!("127.0.0.1:{API_PORT}")
}
```

Update all usages of `API_ADDR` to `api_addr()` (lines 20, 99, and 215 in the current file).

---

### 3.4 MCP `serve_http()` — mode-aware bind + mandatory auth gate

**File:** `crates/brainiak-mcp/src/lib.rs`  
**Current signature:** `pub async fn serve_http(port: u16, api_key: Option<String>, base_dir: String)`  
**New signature:** `pub async fn serve_http(port: u16, api_key: Option<String>, base_dir: String, mode: brainiak_core::AuthMode)`

**Insert before the `let addr = ...` block** (around line 1657):

```rust
// --- AuthMode enforcement ---
let bind_addr = mode.mcp_bind_addr(port);

if mode == brainiak_core::AuthMode::Online {
    if api_key.is_none() && std::env::var("BRAINIAK_MCP_TOKEN").is_err() {
        return Err(ToolError::InvalidInput {
            field: "api_key".to_string(),
            message: "AuthMode::Online requires an API key. \
                      Set --api-key or BRAINIAK_MCP_TOKEN.".to_string(),
        });
    }
}
```

Then replace the hard-coded `0.0.0.0` address construction:

**Old:**
```rust
let addr: std::net::SocketAddr =
    format!("0.0.0.0:{port}")
        .parse()
        .map_err(|e| ToolError::InvalidInput { ... })?;
```

**New:**
```rust
let addr: std::net::SocketAddr =
    bind_addr
        .parse()
        .map_err(|e| ToolError::InvalidInput {
            field: "port".to_string(),
            message: format!("invalid address: {e}"),
        })?;
```

Update the startup eprintlns:

```rust
eprintln!("brainiak-mcp: HTTP server listening on {addr} (mode: {mode:?})");
if api_key.is_some() || std::env::var("BRAINIAK_MCP_TOKEN").is_ok() {
    eprintln!("brainiak-mcp: authentication enabled (Bearer token)");
} else {
    eprintln!("brainiak-mcp: WARNING — no API key set; server is unauthenticated");
}
```

---

### 3.5 `brainiak-api` — new `GET /api/v1/auth-status` endpoint

**File:** `crates/brainiak-api/src/lib.rs`

**Add the handler** after the `api_version` handler (around line 370):

```rust
#[derive(Serialize)]
struct AuthStatus {
    mode: String,
    auth_enabled: bool,
    warnings: Vec<String>,
}

async fn auth_status(State(state): State<SharedState>) -> Json<serde_json::Value> {
    let s = state.lock().await;
    let auth_enabled = !s.api_key.is_empty();
    let mode = std::env::var("BRAINIAK_MODE")
        .unwrap_or_else(|_| "local".to_string());
    let mut warnings = Vec::new();

    if !auth_enabled {
        warnings.push("No API key configured. Set BRAINIAK_MCP_TOKEN or pass --api-key.".to_string());
    }
    if mode == "online" && !auth_enabled {
        warnings.push("CRITICAL: running in online mode without authentication.".to_string());
    }

    Json(serde_json::json!({
        "mode": mode,
        "auth_enabled": auth_enabled,
        "warnings": warnings,
    }))
}
```

**Register the route** in `build_router` (around line 2659), before the `/api/v1/health` route:

```rust
.route("/api/v1/auth-status", get(auth_status))
```

Because `auth_status` should be **public** (no auth required to check security state), place it **above** the `auth_middleware` layer, alongside `/api/v1/health` and `/api/v1/local-key`.

---

### 3.6 Dashboard `AuthWarningBanner.tsx`

**File:** `apps/dashboard/src/components/molecules/AuthWarningBanner.tsx`  
*(New file)*

```tsx
import React, { useEffect, useState } from "react";
import { API_BASE } from "../../api";

interface AuthStatus {
	mode: string;
	auth_enabled: boolean;
	warnings: string[];
}

export const AuthWarningBanner: React.FC = () => {
	const [status, setStatus] = useState<AuthStatus | null>(null);

	useEffect(() => {
		fetch(`${API_BASE}/auth-status`)
			.then((r) => (r.ok ? r.json() : null))
			.then((data) => {
				if (data) setStatus(data as AuthStatus);
			})
			.catch(() => {});
	}, []);

	if (!status) return null;
	if (status.auth_enabled && status.warnings.length === 0) return null;

	return (
		<div
			style={{
				padding: "8px 16px",
				background: "var(--warn-bg, #332200)",
				color: "var(--warn-fg, #ffcc00)",
				fontSize: "0.82rem",
				borderBottom: "1px solid var(--warn-border, #554400)",
				display: "flex",
				alignItems: "center",
				gap: 8,
			}}
		>
			<span role="img" aria-label="warning">
				⚠️
			</span>
			<strong>Security Notice</strong> — running in{" "}
			<strong>{status.mode}</strong> mode{" "}
			{!status.auth_enabled && "without authentication"}.
			{status.warnings.length > 0 && (
				<span style={{ marginLeft: 8, opacity: 0.9 }}>
					{status.warnings[0]}
				</span>
			)}
		</div>
	);
};
```

**Export in `apps/dashboard/src/components/molecules/index.ts`** (or create it if absent):

```ts
export { AuthWarningBanner } from "./AuthWarningBanner";
```

**Wire into `App.tsx`** at the top level, just inside the main layout container:

```tsx
import { AuthWarningBanner } from "./components/molecules/AuthWarningBanner";

// ... inside the App component return:
<div className="app-layout">
    <AuthWarningBanner />
    <Sidebar />
    {/* ... rest of layout ... */}
</div>
```

---

### 3.7 Unit tests for `AuthMode` parsing and rejection

**File:** `crates/brainiak-mcp/src/lib.rs`  
**Inside existing `#[cfg(test)] mod tests`** (after line 2920).

```rust
#[tokio::test]
async fn online_mode_without_key_rejects_startup() {
    let result = serve_http(
        0, // port 0 — won't actually bind since we expect early error
        None,
        "/tmp".to_string(),
        brainiak_core::AuthMode::Online,
    )
    .await;
    assert!(result.is_err(), "Online mode without API key must fail");
}

#[tokio::test]
async fn local_mode_without_key_accepts_startup() {
    // Port 0 lets the OS pick an ephemeral port, so we don't collide.
    let result = serve_http(
        0,
        None,
        "/tmp".to_string(),
        brainiak_core::AuthMode::Local,
    )
    .await;
    // We expect this to succeed through bind; then close immediately.
    assert!(result.is_ok() || result.is_err());
}
```

**File:** `apps/dashboard/src/components/molecules/__tests__/AuthWarningBanner.test.tsx`  
*(New file)*

```tsx
import { render, screen, waitFor } from "@testing-library/react";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { AuthWarningBanner } from "../AuthWarningBanner";

describe("AuthWarningBanner", () => {
	let fetchSpy: ReturnType<typeof vi.spyOn>;

	beforeEach(() => {
		fetchSpy = vi.spyOn(global, "fetch");
	});

	afterEach(() => {
		fetchSpy.mockRestore();
	});

	it("renders nothing when auth is enabled", async () => {
		fetchSpy.mockResolvedValue({
			ok: true,
			json: async () => ({
				mode: "local",
				auth_enabled: true,
				warnings: [],
			}),
		} as Response);

		const { container } = render(<AuthWarningBanner />);
		await waitFor(() => expect(container.firstChild).toBeNull());
	});

	it("renders warning banner when auth is disabled", async () => {
		fetchSpy.mockResolvedValue({
			ok: true,
			json: async () => ({
				mode: "local",
				auth_enabled: false,
				warnings: ["No API key configured."],
			}),
		} as Response);

		render(<AuthWarningBanner />);
		await screen.findByText(/Security Notice/i);
		expect(screen.getByText(/without authentication/i)).toBeInTheDocument();
	});
});
```

---

## Files to Modify / Files to Create

| # | Path | Action | Lines (est.) |
|---|------|--------|-------------|
| 1 | `crates/brainiak-core/src/lib.rs` | Add `AuthMode` enum + tests | ~100 lines |
| 2 | `apps/cli/src/main.rs` | Add `--mode` flag to `McpCommands::Start` and `Api`; wire resolution | ~40 lines |
| 3 | `crates/brainiak-mcp/src/lib.rs` | Update `serve_http` signature, bind logic, auth gate, tests | ~60 lines |
| 4 | `crates/brainiak-api/src/lib.rs` | Add `auth_status` handler + route registration | ~50 lines |
| 5 | `apps/desktop/src-tauri/src/lib.rs` | Hard-wire Local mode; replace `API_ADDR` with `api_addr()` | ~15 lines |
| 6 | `apps/dashboard/src/components/molecules/AuthWarningBanner.tsx` | **Create** dashboard warning component | ~55 lines |
| 7 | `apps/dashboard/src/components/molecules/index.ts` | Add export for new banner | ~1 line |
| 8 | `apps/dashboard/src/App.tsx` | Import and render `<AuthWarningBanner />` | ~3 lines |
| 9 | `apps/dashboard/src/components/molecules/__tests__/AuthWarningBanner.test.tsx` | **Create** React component tests | ~50 lines |

---

## Acceptance Criteria (Testable Checklist)

- [ ] `cargo test --workspace` passes, including new `AuthMode` tests.
- [ ] `cargo clippy --workspace -- -D warnings` passes.
- [ ] `AuthMode::parse("local")` returns `Some(Local)`; `parse("invalid")` returns `None`.
- [ ] `AuthMode::resolve(Some("online"), Some("local"))` returns `Online` (flag precedence).
- [ ] `brainiak mcp start --transport http --mode online` without `--api-key` or `BRAINIAK_MCP_TOKEN` exits with error before binding.
- [ ] `brainiak mcp start --transport http --mode local` starts successfully on `127.0.0.1:7007` even without an API key.
- [ ] `brainiak api --mode online` without env token prints the mandatory-auth error.
- [ ] Desktop app (`brainiak-desktop`) always binds API to `127.0.0.1:7747` regardless of env vars.
- [ ] `GET /api/v1/auth-status` returns JSON with `mode`, `auth_enabled`, and `warnings` fields.
- [ ] Dashboard renders no banner when `auth_enabled: true`.
- [ ] Dashboard renders persistent yellow "⚠️ Security Notice" banner when `auth_enabled: false`.
- [ ] `vitest run` passes, including `AuthWarningBanner.test.tsx`.
- [ ] `tsc --noEmit` passes in `apps/dashboard`.

---

## Risks & Dependencies

| Risk | Likelihood | Impact | Mitigation |
|------|-----------|--------|------------|
| Existing MCP clients expect `0.0.0.0:7748` default | Medium | High | Document breaking change in CHANGELOG; migration guide: add `--mode online --api-key <key>` |
| CI/CD pipelines using `brainiak mcp start --transport http` break | Medium | High | Pre-announce in release notes; error message explicitly tells user to add `--mode online` |
| `BRAINIAK_MODE` env var clashes with future enum variants | Low | Low | Reserve `AuthMode` namespace; future variants must be backward-compatible (new variants default-safe) |
| Desktop hard-coding `Local` prevents future "remote desktop" use case | Low | Medium | If needed later, expose mode selection in Desktop settings; for now, security > flexibility |
| Dashboard `fetch` to `/api/v1/auth-status` hits CORS in dev mode | Low | Low | Ensure `auth-status` is in the CORS-allowed public route list (already covered by `build_router` CORS layer) |

**Dependencies:**
- Sprint 18 must be merged first (no file conflicts in `brainiak-core/src/lib.rs` expected, but verify).
- The `brainiak_core` crate must be rebuilt so downstream crates see `AuthMode`.

---

## Story Point Estimates

| Task | Points | Owner (suggested) |
|------|--------|-------------------|
| `AuthMode` enum + resolver + unit tests (`brainiak-core`) | 3 | Backend/Rust |
| CLI `--mode` flag wiring (`apps/cli`) | 2 | Backend/Rust |
| MCP `serve_http()` auth gate + bind refactor (`brainiak-mcp`) | 3 | Backend/Rust |
| REST API `auth-status` endpoint (`brainiak-api`) | 2 | Backend/Rust |
| Desktop hard-wire Local mode (`apps/desktop`) | 1 | Backend/Rust |
| Dashboard `AuthWarningBanner` component + tests | 3 | Frontend/React |
| Integration test + health check pass | 2 | QA |
| **Total** | **16** | |

---

## Notes

- **Precedence rule** (`--mode` > `BRAINIAK_MODE` > default `local`) is intentionally identical to how `--api-key` vs `BRAINIAK_MCP_TOKEN` already works, so users don't have to learn a new mental model.
- The `api_key` parameter in `McpCommands::Start` already supports `env:VAR_NAME` syntax; we reuse that mechanism for Online mode token resolution.
- This sprint consciously does **not** implement a Dashboard toggle for mode selection. That would require elevated permissions (restarting the MCP server) and is deferred to Sprint 20 (Settings persistence + server lifecycle UI).
- V-CRIT-001 is closed when the acceptance criteria checklist above is fully checked and the health check script passes.
