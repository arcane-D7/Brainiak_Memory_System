# Sprint 51: Security Critical Fixes

> **Date:** 2026-07-03
> **Sprint:** 51
> **Theme:** Eliminate all critical and high-severity security vulnerabilities identified in the pre-beta audit
> **Duration:** 1 week
> **Dependencies:** Sprint 50 (Brainiak Terminal Shell)
> **Status:** ✅ Complete — commit `e7306e9`
> **Audit Reference:** Pre-Beta Audit 2026-07-03 — Security Findings #1–#9

---

## 1. Executive Summary

The pre-beta security audit identified **4 critical** and **5 high-severity** vulnerabilities that block any beta release. The most severe are command injection in the gateway `run_command` (shell metacharacters bypass the allowlist), an unauthenticated internal MCP HTTP backend, and a missing allowlist in the MCP `terminal_run_tool`. This sprint eliminates all 9 findings by enforcing argv-based execution, adding authentication, sanitizing path inputs, and hardening file permissions.

---

## 2. Goals & Objectives

| #   | Goal                                   | KPI                                           | Audit Gap Addressed |
| --- | -------------------------------------- | --------------------------------------------- | ------------------- |
| G1  | Eliminate command injection in gateway | Zero shell-metacharacter bypasses             | Finding #1          |
| G2  | Add allowlist to MCP terminal tools    | terminal_run rejects non-allowlisted commands | Finding #2          |
| G3  | Authenticate internal MCP HTTP backend | No unauthenticated tool calls possible        | Finding #3          |
| G4  | Fix all high-severity findings         | 0 critical, 0 high vulnerabilities            | Findings #5–#9      |

---

## 3. Tickets

### UX-5101: Fix Command Injection in `exec_run_command`

**Priority:** P0
**Type:** Security
**Files:**

- `crates/brainiak-gateway/src/tools/executor.rs`

**Description:**

The current `exec_run_command` passes the raw command string to `brainiak-terminal run`, which invokes the native shell with `-c`/`-Command`. This allows shell metacharacters (`;`, `|`, `&&`, `$()`) to bypass the allowlist.

Replace the shell-based execution with argv-based execution:

1. Parse the command string into an argv array using `shlex` (add `shlex` to `Cargo.toml` dependencies)
2. Validate the first token against the allowlist (resolved via `which`/`where`, not just `file_stem`)
3. Pass the argv array to `std::process::Command::new(program).args(args)` directly — never invoke a shell
4. If the command requires shell features (pipes, redirects), reject it unless explicitly approved

```rust
fn exec_run_command(&self, call: &ToolCall, workspace_root: &Path) -> Result<String, ExecutionError> {
    let cmd_str = call.arguments.get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ExecutionError::ValidationFailed("missing 'command'".into()))?;

    // Parse into argv — never pass to shell
    let argv = shlex::split(cmd_str)
        .ok_or_else(|| ExecutionError::ValidationFailed("failed to parse command".into()))?;

    if argv.is_empty() {
        return Err(ExecutionError::ValidationFailed("empty command".into()));
    }

    let program = &argv[0];
    let program_args = &argv[1..];

    // Resolve and validate against allowlist
    let resolved = which::which(program)
        .map_err(|_| ExecutionError::ValidationFailed(format!("command '{}' not found in PATH", program)))?;

    let program_name = resolved.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(program);

    if !self.policy.allowed_commands.iter().any(|c| c == program_name || c == program) {
        return Err(ExecutionError::ValidationFailed(format!(
            "command '{}' is not in the allowlist (allowed: {})",
            program, self.policy.allowed_commands.join(", ")
        )));
    }

    // Execute directly — no shell
    let output = std::process::Command::new(&resolved)
        .args(program_args)
        .current_dir(workspace_root)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .map_err(|e| ExecutionError::ExecutionError(format!("failed to execute: {e}")))?;

    // ... output handling (keep existing truncation logic)
}
```

**Acceptance Criteria:**

- `shlex` added to `brainiak-gateway/Cargo.toml`
- `which` crate added to dependencies
- Commands are parsed into argv and executed directly — no shell invocation
- Allowlist checks resolved binary path, not just `file_stem`
- Test: `echo hello; cat /etc/passwd` is rejected (semicolons not in allowlisted program)
- Test: `echo "hello world"` works correctly (quoted arguments preserved)
- All existing tests pass (update ignored tests that required `brainiak-terminal`)

---

### UX-5102: Add Allowlist and Validation to MCP `terminal_run_tool`

**Priority:** P0
**Type:** Security
**Files:**

- `crates/brainiak-mcp/src/tools/terminal.rs`

**Description:**

The MCP `terminal_run_tool` currently forwards arbitrary commands to `brainiak-terminal` with no allowlist, no `cwd` boundary check, and no timeout ceiling.

Add the following validations:

1. **Command allowlist:** Define a default allowlist (same as gateway: `cargo`, `npm`, `npx`, `pnpm`, `node`, `tsc`, `vitest`, `biome`, `git`, `pwsh`, `powershell`, `rustc`, `rustfmt`, `clippy-driver`, `echo`). Parse the command with `shlex` and validate the first token.
2. **CWD validation:** If `cwd` is provided, verify it resolves within the workspace root (use `resolve_file_path` pattern from `files.rs`).
3. **Timeout ceiling:** Cap timeout at 600 seconds (10 minutes). Reject values > 600.
4. **Output limit:** Truncate output to 1MB (matching gateway behavior).

```rust
const DEFAULT_ALLOWED_COMMANDS: &[&str] = &[
    "cargo", "npm", "npx", "pnpm", "node", "tsc", "vitest", "biome",
    "git", "pwsh", "powershell", "rustc", "rustfmt", "clippy-driver", "echo",
];
const MAX_TIMEOUT_SECS: u64 = 600;
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

pub fn terminal_run_tool(request: &ToolRequest) -> Result<ToolResponse, ToolError> {
    let command = request.args.get("command")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::InvalidArgs("missing 'command'".into()))?;

    // Parse and validate command
    let argv = shlex::split(command)
        .ok_or_else(|| ToolError::InvalidArgs("failed to parse command".into()))?;

    if argv.is_empty() {
        return Err(ToolError::InvalidArgs("empty command".into()));
    }

    let program = &argv[0];
    let program_name = Path::new(program).file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(program);

    if !DEFAULT_ALLOWED_COMMANDS.contains(&program_name) && !DEFAULT_ALLOWED_COMMANDS.contains(&program) {
        return Err(ToolError::CommandBlocked(format!(
            "command '{}' is not in the allowlist", program
        )));
    }

    // Validate timeout
    let timeout = request.args.get("timeout")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    if timeout > MAX_TIMEOUT_SECS {
        return Err(ToolError::InvalidArgs(format!(
            "timeout {} exceeds maximum of {} seconds", timeout, MAX_TIMEOUT_SECS
        )));
    }

    // ... rest of execution (keep existing delegation to brainiak-terminal)
}
```

**Acceptance Criteria:**

- `shlex` added to `brainiak-mcp/Cargo.toml`
- Commands are parsed and validated against allowlist before delegation
- Timeout > 600 seconds is rejected
- CWD is validated against workspace root if provided
- Output is truncated to 1MB
- Test: `rm -rf /` is rejected (`rm` not in allowlist)
- Test: `cargo build` is accepted
- Test: timeout=9999 is rejected
- All existing tests pass

---

### UX-5103: Authenticate Internal MCP HTTP Backend

**Priority:** P0
**Type:** Security
**Files:**

- `crates/brainiak-mcp/src/transport/stdio.rs`
- `crates/brainiak-mcp/src/transport/http.rs`

**Description:**

The internal HTTP backend started by `serve_stdio` uses `serve_http(MCP_HTTP_PORT, None, ...)` — the `api_key` is always `None`, so any local process can invoke tools at `127.0.0.1:7748/mcp/rpc`.

Fix:

1. In `serve_stdio`, read `BRAINIAK_MCP_TOKEN` from environment
2. If token is set, pass it to `serve_http` as the `api_key`
3. If token is NOT set, refuse to start the HTTP backend (return an error)
4. In `http.rs`, enforce authentication on every request when `api_key` is `Some(...)`

```rust
// In stdio.rs serve_stdio():
let api_key = std::env::var("BRAINIAK_MCP_TOKEN")
    .map_err(|_| anyhow::anyhow!(
        "BRAINIAK_MCP_TOKEN environment variable is required for MCP server startup"
    ))?;

// Start HTTP backend with authentication
let base_owned = base_dir.to_string_lossy().to_string();
std::thread::spawn(move || {
    crate::transport::http::serve_http(MCP_HTTP_PORT, Some(api_key), base_owned);
});
```

**Acceptance Criteria:**

- `BRAINIAK_MCP_TOKEN` is required to start the MCP server
- If token is missing, server refuses to start with a clear error message
- HTTP backend rejects requests without valid `Authorization: Bearer <token>` header
- Test: request without auth header returns 401
- Test: request with correct auth header succeeds
- All existing tests updated to set `BRAINIAK_MCP_TOKEN` in test env

---

### UX-5104: Constant-Time API Key Comparison

**Priority:** P0
**Type:** Security
**Files:**

- `crates/brainiak-mcp/src/transport/http.rs`

**Description:**

The current API key comparison uses `bearer != expected_key`, which is a short-circuiting string comparison vulnerable to timing attacks.

Replace with a constant-time comparison:

```rust
fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut result = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        result |= x ^ y;
    }
    result == 0
}

// In the auth check:
if !constant_time_eq(&bearer, &expected_key) {
    return Response::builder()
        .status(401)
        .body(Body::from("Unauthorized"))
        .unwrap();
}
```

**Acceptance Criteria:**

- `constant_time_eq` function added to `http.rs`
- All bearer token comparisons use `constant_time_eq`
- Test: correct token returns 200
- Test: wrong token returns 401
- Test: timing is constant regardless of match length (optional benchmark)

---

### UX-5105: Sanitize `workspace_id` and `staging_id` Against Path Traversal

**Priority:** P1
**Type:** Security
**Files:**

- `crates/brainiak-mcp/src/lib.rs`

**Description:**

The `staging_dir` function concatenates `workspace_id` and `staging_id` directly into a filesystem path without sanitizing `..`, absolute paths, or special characters.

Add validation:

```rust
fn validate_identifier(id: &str) -> Result<(), ToolError> {
    // Only allow alphanumeric, dash, underscore
    if id.is_empty() || id.len() > 128 {
        return Err(ToolError::InvalidArgs("identifier must be 1-128 chars".into()));
    }
    if !id.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
        return Err(ToolError::InvalidArgs(
            "identifier may only contain alphanumeric, dash, and underscore".into()
        ));
    }
    Ok(())
}

fn staging_dir(workspace_id: &str, staging_id: &str) -> Result<PathBuf, ToolError> {
    validate_identifier(workspace_id)?;
    validate_identifier(staging_id)?;
    // ... existing path construction
}
```

**Acceptance Criteria:**

- `validate_identifier` function added
- `staging_dir` validates both `workspace_id` and `staging_id`
- Test: `workspace_id = "../../etc"` is rejected
- Test: `staging_id = "foo/bar"` is rejected
- Test: valid identifiers work correctly
- All existing tests pass

---

### UX-5106: Set Restrictive Permissions on Terminal Log Files

**Priority:** P1
**Type:** Security
**Files:**

- `crates/brainiak-terminal/src/log.rs`

**Description:**

Terminal session logs are written to `%TEMP%/brainiak-terminals/` with default filesystem permissions. On shared systems, other users can read command output.

Fix:

1. Create `log_dir` with `0o700` permissions on Unix
2. Set file permissions to `0o600` on log files

```rust
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

fn ensure_log_dir() -> Result<PathBuf, std::io::Error> {
    let dir = log_dir();
    if !dir.exists() {
        std::fs::create_dir_all(&dir)?;
        #[cfg(unix)]
        {
            let perms = std::fs::Permissions::from_mode(0o700);
            std::fs::set_permissions(&dir, perms)?;
        }
    }
    Ok(dir)
}

fn create_log_file(session_id: &str) -> Result<File, std::io::Error> {
    let path = ensure_log_dir()?.join(format!("{session_id}.log"));
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    #[cfg(unix)]
    {
        let perms = std::fs::Permissions::from_mode(0o600);
        std::fs::set_permissions(&path, perms)?;
    }
    Ok(file)
}
```

**Acceptance Criteria:**

- On Unix, `log_dir` is created with mode `0o700`
- On Unix, log files are created with mode `0o600`
- On Windows, ACLs inherit from parent (default behavior is acceptable)
- Test: directory permissions are `0o700` (Unix only)
- All existing tests pass

---

### UX-5107: Fix Symlink Escape in `resolve_file_path`

**Priority:** P1
**Type:** Security
**Files:**

- `crates/brainiak-mcp/src/tools/files.rs`

**Description:**

When `canonicalize` fails (e.g., the file doesn't exist yet), `resolve_file_path` falls back to a non-canonicalized path, allowing symlink escape for new files.

Fix: Canonicalize the parent directory and verify the final path is within the workspace root:

```rust
pub fn resolve_file_path(file_path: &str) -> Result<PathBuf, ToolError> {
    let workspace_root = get_workspace_root()?;
    let path = Path::new(file_path);

    let full_path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        workspace_root.join(path)
    };

    // Try canonicalize first
    if let Ok(canonical) = full_path.canonicalize() {
        if !canonical.starts_with(&workspace_root) {
            return Err(ToolError::PathEscape(file_path.into()));
        }
        return Ok(canonical);
    }

    // For non-existent files, canonicalize the parent and join
    let parent = full_path.parent()
        .ok_or_else(|| ToolError::InvalidArgs("invalid path".into()))?;

    let canonical_parent = parent.canonicalize()
        .map_err(|_| ToolError::InvalidArgs("parent directory does not exist".into()))?;

    let final_path = canonical_parent.join(full_path.file_name()
        .ok_or_else(|| ToolError::InvalidArgs("invalid file name".into()))?);

    if !final_path.starts_with(&workspace_root) {
        return Err(ToolError::PathEscape(file_path.into()));
    }

    Ok(final_path)
}
```

**Acceptance Criteria:**

- Non-existent files are resolved via parent canonicalization
- Symlink escape is prevented for new file creation
- Test: creating a file through a symlink outside workspace is rejected
- Test: creating a new file inside workspace works correctly
- All existing tests pass

---

### UX-5108: Validate `_proxy_cwd` Against Registered Workspace Roots

**Priority:** P1
**Type:** Security
**Files:**

- `crates/brainiak-mcp/src/transport/http.rs`
- `crates/brainiak-mcp/src/transport/proxy.rs`

**Description:**

The primary HTTP server accepts `_proxy_cwd` from any direct HTTP caller, allowing workspace detection manipulation.

Fix:

1. In `http.rs`, when processing `_proxy_cwd`, validate it against registered workspace roots
2. If `_proxy_cwd` doesn't match any registered workspace, reject the request
3. If `workspace_id` is explicitly provided, use that instead and ignore `_proxy_cwd`

```rust
fn resolve_workspace_id(args: &serde_json::Value) -> Result<String, ToolError> {
    // Explicit workspace_id always wins
    if let Some(ws_id) = args.get("workspace_id").and_then(|v| v.as_str()) {
        return Ok(ws_id.to_string());
    }

    // Validate _proxy_cwd against registered workspaces
    if let Some(proxy_cwd) = args.get("_proxy_cwd").and_then(|v| v.as_str()) {
        let cwd_path = Path::new(proxy_cwd);
        let canonical = cwd_path.canonicalize()
            .map_err(|_| ToolError::InvalidArgs("invalid _proxy_cwd".into()))?;

        // Check against registered workspace roots
        let storage = StoragePool::global(&db_path)?;
        let workspaces = storage.list_workspaces()?;
        let matching = workspaces.iter().find(|ws| {
            Path::new(&ws.root_path).canonicalize()
                .map(|root| canonical.starts_with(&root))
                .unwrap_or(false)
        });

        match matching {
            Some(ws) => Ok(ws.id.clone()),
            None => return Err(ToolError::InvalidArgs(
                "_proxy_cwd does not match any registered workspace".into()
            )),
        }
    } else {
        Err(ToolError::InvalidArgs("missing workspace_id or _proxy_cwd".into()))
    }
}
```

**Acceptance Criteria:**

- `_proxy_cwd` is validated against registered workspace roots
- Requests with unregistered `_proxy_cwd` are rejected
- Explicit `workspace_id` takes precedence and bypasses `_proxy_cwd` validation
- Test: request with valid `_proxy_cwd` succeeds
- Test: request with unregistered `_proxy_cwd` is rejected
- All existing tests pass

---

## 4. Security Scorecard

| Metric                    | Before | Target |
| ------------------------- | ------ | ------ |
| Critical vulnerabilities  | 4      | 0      |
| High vulnerabilities      | 5      | 0      |
| Allowlist bypass possible | Yes    | No     |
| Unauthenticated endpoints | 1      | 0      |
| Path traversal vectors    | 3      | 0      |

---

## 5. Acceptance Criteria

- [ ] UX-5101: Command injection eliminated — argv-based execution
- [ ] UX-5102: MCP terminal tools enforce allowlist
- [ ] UX-5103: MCP HTTP backend requires authentication
- [ ] UX-5104: API key comparison is constant-time
- [ ] UX-5105: Path traversal in staging_dir prevented
- [ ] UX-5106: Terminal logs have restrictive permissions
- [ ] UX-5107: Symlink escape in resolve_file_path fixed
- [ ] UX-5108: \_proxy_cwd validated against workspace roots
- [ ] All 1178+ existing tests pass
- [ ] `cargo clippy --workspace -- -D warnings` passes
- [ ] `pwsh -File scripts/health-check.ps1` exits 0

---

## 6. Definition of Done

- [ ] UX-5101: Fix command injection in exec_run_command
- [ ] UX-5102: Add allowlist to terminal_run_tool
- [ ] UX-5103: Authenticate internal MCP HTTP backend
- [ ] UX-5104: Constant-time API key comparison
- [ ] UX-5105: Sanitize workspace_id/staging_id
- [ ] UX-5106: Restrictive permissions on terminal logs
- [ ] UX-5107: Fix symlink escape in resolve_file_path
- [ ] UX-5108: Validate \_proxy_cwd against workspace roots
