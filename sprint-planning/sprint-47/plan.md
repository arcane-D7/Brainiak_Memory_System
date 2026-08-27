# Sprint 47: Security Hardening & Architecture

> **Date:** 2026-06-21
> **Sprint:** 47
> **Theme:** Harden path traversal, add command allowlist, bridge gateway to MCP tools, wire YAML profiles
> **Duration:** 2 weeks
> **Dependencies:** Sprint 46 (Performance Critical Fixes)
> **Status:** ✅ Complete — commit `d4cf51b`
> **Audit Reference:** Tool Audit Report — H-2, H-4, H-5, M-3, M-5, A-2, A-4

---

## 1. Executive Summary

After fixing critical bugs and performance bottlenecks, this sprint addresses the remaining high-severity security and architecture issues: the gateway `run_command` has no command allowlist, path traversal protection doesn't handle symlinks/UNC paths, MCP file tools lack workspace root enforcement, the gateway tool loop can't access MCP tools, and YAML profiles are dead code. This sprint also adds HMAC-signed health tokens and expands the secret policy pattern list.

---

## 2. Goals & Objectives

| #   | Goal                                             | KPI                                              | Audit Gap Addressed |
| --- | ------------------------------------------------ | ------------------------------------------------ | ------------------- |
| G1  | Add command allowlist to gateway `run_command`   | Only allowlisted executables run                 | H-2                 |
| G2  | Harden path traversal protection                 | Symlinks, UNC, case-insensitive handled          | H-5                 |
| G3  | Add workspace root enforcement to MCP file tools | All file ops constrained to workspace            | H-4                 |
| G4  | Expand secret policy patterns                    | 15+ credential file patterns blocked             | M-3                 |
| G5  | Add HMAC signing for health tokens               | Tokens are cryptographically signed              | M-5                 |
| G6  | Bridge gateway tool loop to MCP tools            | LLM can call search_workspace, find_symbol, etc. | A-2                 |
| G7  | Wire YAML profiles into pipeline                 | --profiles flag has runtime effect               | A-4                 |

---

## 3. Tickets

### UX-4701: Add Command Allowlist to Gateway `run_command`

**Priority:** P1
**Type:** Security
**Files:**

- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-gateway/src/tools/registry.rs`
- `crates/brainiak-gateway/src/config.rs`

**Description:**

`run_command` splits the command on whitespace and passes `parts[0]` directly to `Command::new()`. Any executable in PATH can be launched. Add a configurable allowlist:

```rust
pub struct ExecutionPolicy {
    pub timeout_ms: u64,
    pub allowed_commands: Vec<String>,  // NEW
}

impl Default for ExecutionPolicy {
    fn default() -> Self {
        Self {
            timeout_ms: 30_000,
            allowed_commands: vec![
                "cargo".into(), "npm".into(), "npx".into(), "pnpm".into(),
                "node".into(), "tsc".into(), "vitest".into(), "biome".into(),
                "git".into(), "pwsh".into(), "powershell".into(),
                "rustc".into(), "rustfmt".into(), "clippy-driver".into(),
            ],
        }
    }
}
```

In `exec_run_command`:

```rust
let executable = parts[0];
if !self.policy.allowed_commands.contains(&executable.to_string()) {
    return Err(ExecutionError::ExecutionError(format!(
        "command '{}' is not in the allowlist. Allowed: {:?}",
        executable, self.policy.allowed_commands
    )));
}
```

Also make the allowlist configurable via YAML:

```yaml
tools:
  run_command:
    allowed: [cargo, npm, git, node]
```

**Acceptance Criteria:**

- Only allowlisted commands can be executed
- Non-allowlisted commands return a clear error
- Allowlist is configurable via YAML
- Default allowlist covers common dev tools
- New test: `cargo --version` succeeds
- New test: `rm -rf /` is rejected
- New test: custom allowlist from YAML works
- Existing tests pass

---

### UX-4702: Harden Path Traversal Protection

**Priority:** P1
**Type:** Security
**Files:**

- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-gateway/src/tools/validation.rs`

**Description:**

`resolve_workspace_path()` rejects `..` but doesn't handle:

- Symlinks/junctions pointing outside the workspace
- Windows case-insensitive path comparisons
- UNC paths (`\\server\share\...`)
- NTFS alternate data streams (`file:secret.txt`)
- Device paths (`\\.\PhysicalDrive0`)

Hardening:

```rust
fn resolve_workspace_path(&self, path_str: &str, workspace_root: &Path) -> Result<PathBuf, ExecutionError> {
    // 1. Reject .. traversal (existing)
    if path_str.contains("..") {
        return Err(ExecutionError::ExecutionError("path contains '..'".into()));
    }

    // 2. Reject UNC paths
    if path_str.starts_with("\\\\") || path_str.starts_with("//") {
        return Err(ExecutionError::ExecutionError("UNC paths not allowed".into()));
    }

    // 3. Reject device paths (Windows)
    if path_str.starts_with("\\\\.\\") {
        return Err(ExecutionError::ExecutionError("device paths not allowed".into()));
    }

    // 4. Reject NTFS alternate data streams
    if path_str.contains("::") {
        return Err(ExecutionError::ExecutionError("alternate data streams not allowed".into()));
    }

    let resolved = workspace_root.join(path_str);

    // 5. Canonicalize and check starts_with (existing logic)
    let canonical_root = workspace_root.canonicalize().unwrap_or_else(|_| workspace_root.to_path_buf());
    let canonical_resolved = resolved.canonicalize().unwrap_or_else(|_| resolved.clone());

    // 6. On Windows, normalize case for comparison
    #[cfg(windows)]
    {
        let root_lower = canonical_root.to_string_lossy().to_lowercase();
        let resolved_lower = canonical_resolved.to_string_lossy().to_lowercase();
        if !resolved_lower.starts_with(&root_lower) {
            return Err(ExecutionError::ExecutionError("path escapes workspace".into()));
        }
    }
    #[cfg(not(windows))]
    {
        if !canonical_resolved.starts_with(&canonical_root) {
            return Err(ExecutionError::ExecutionError("path escapes workspace".into()));
        }
    }

    // 7. Check for symlink escape
    if canonical_resolved.is_symlink() {
        let target = std::fs::read_link(&canonical_resolved)?;
        if !target.starts_with(&canonical_root) {
            return Err(ExecutionError::ExecutionError("symlink escapes workspace".into()));
        }
    }

    Ok(canonical_resolved)
}
```

**Acceptance Criteria:**

- UNC paths are rejected
- Device paths are rejected
- NTFS alternate data streams are rejected
- Windows case-insensitive comparison works
- Symlinks pointing outside workspace are rejected
- New tests for each bypass vector
- Existing tests pass

---

### UX-4703: Add Workspace Root Enforcement to MCP File Tools

**Priority:** P1
**Type:** Security
**Files:**

- `crates/brainiak-mcp/src/tools/files.rs`
- `crates/brainiak-mcp/src/tools/skeletonize.rs`
- `crates/brainiak-mcp/src/lib.rs`

**Description:**

MCP file tools (`read_file`, `write_file`, `apply_patch`, `replace_ast_node`, `insert_class_method`, `outline_module`, `preview_patch`) check for `..` and absolute paths but read/write relative to the process CWD. If the MCP server CWD changes, files outside the intended workspace can be accessed.

Add workspace root enforcement:

```rust
// In lib.rs — pass workspace_root to file tools
fn get_workspace_root(workspace_id: &str, db_path: &str) -> Result<PathBuf> {
    let storage = Storage::open(db_path)?;
    let workspaces = storage.list_workspaces()?;
    let ws = workspaces.iter()
        .find(|w| w.id == workspace_id)
        .ok_or_else(|| anyhow!("workspace not found"))?;
    let root = ws.roots.first()
        .ok_or_else(|| anyhow!("workspace has no root"))?;
    Ok(PathBuf::from(root))
}

// In files.rs — resolve paths against workspace root
fn resolve_file_path(file_path: &str, workspace_root: &Path) -> Result<PathBuf> {
    if file_path.contains("..") {
        bail!("path contains '..'");
    }
    if file_path.starts_with('/') || file_path.contains(":\\") {
        bail!("absolute paths not allowed");
    }
    let resolved = workspace_root.join(file_path);
    let canonical = resolved.canonicalize().unwrap_or_else(|_| resolved.clone());
    if !canonical.starts_with(workspace_root) {
        bail!("path escapes workspace boundary");
    }
    Ok(canonical)
}
```

Update all file tool handlers to use `resolve_file_path()`.

**Acceptance Criteria:**

- All MCP file tools resolve paths against the workspace root
- Paths escaping the workspace are rejected
- CWD changes don't affect file tool behavior
- New test: file tool with `../` path is rejected
- New test: file tool with valid relative path works
- Existing tests pass

---

### UX-4704: Expand Secret Policy Patterns

**Priority:** P2
**Type:** Security
**Files:**

- `crates/brainiak-gateway/src/tools/validation.rs`

**Description:**

The blocked patterns list only catches `.env`, `.ssh`, `private_key`. It misses many common credential files.

Expand the pattern list:

```rust
fn check_secret_policy(path: &Path) -> Result<(), ValidationError> {
    let path_str = path.to_string_lossy().to_lowercase();
    let blocked_patterns = [
        // Existing
        ".env", ".ssh", "private_key", "id_rsa", "id_ed25519",
        // Environment files
        ".env.local", ".env.production", ".env.development", ".env.staging",
        // Credential files
        "credentials", "token", "secret", "password", "api-key", "apikey",
        ".gitconfig", ".netrc", ".npmrc", ".pypirc",
        ".docker/config.json", "config.json",
        // Cloud credentials
        ".aws/credentials", ".azure", ".gcloud",
        // SSH/GPG
        ".gnupg", "authorized_keys", "known_hosts",
        // Database
        ".pgpass", "my.cnf", "redis.conf",
    ];

    for pattern in &blocked_patterns {
        if path_str.contains(pattern) {
            return Err(ValidationError::SecretPolicyViolation(path.to_path_buf()));
        }
    }
    Ok(())
}
```

**Acceptance Criteria:**

- 20+ credential file patterns are blocked
- `.env.local`, `.gitconfig`, `.netrc`, `.npmrc` are blocked
- Cloud credential directories are blocked
- New tests for each new pattern
- Existing tests pass

---

### UX-4705: Add HMAC Signing for Health Tokens

**Priority:** P2
**Type:** Security
**Files:**

- `crates/brainiak-mcp/src/tools/files.rs`
- `crates/brainiak-mcp/src/utils/tokens.rs` (new)

**Description:**

Health tokens are validated purely by format: must start with `"health-"` and contain a timestamp within 3600s. An attacker who observes one token can forge tokens within the time window.

Implement HMAC-signed tokens:

```rust
// crates/brainiak-mcp/src/utils/tokens.rs
use hmac::{Hmac, Mac};
use sha2::Sha256;

pub fn generate_health_token(workspace_id: &str, secret: &[u8]) -> String {
    let timestamp = chrono::Utc::now().timestamp();
    let payload = format!("health-{}-{}", workspace_id, timestamp);
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).unwrap();
    mac.update(payload.as_bytes());
    let signature = hex::encode(mac.finalize().into_bytes());
    format!("{}.{}", payload, signature)
}

pub fn validate_health_token(token: &str, secret: &[u8]) -> Result<()> {
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 2 {
        bail!("invalid token format");
    }
    let payload = parts[0];
    let signature = parts[1];

    let mut mac = Hmac::<Sha256>::new_from_slice(secret)?;
    mac.update(payload.as_bytes());
    mac.verify_slice(hex::decode(signature)?.as_slice())?;

    // Check timestamp
    let timestamp: i64 = payload.rsplit('-').next()
        .ok_or_else(|| anyhow!("missing timestamp"))?
        .parse()?;
    let now = chrono::Utc::now().timestamp();
    if now - timestamp > 3600 {
        bail!("token expired");
    }

    Ok(())
}
```

The secret is derived from the workspace encryption key or a dedicated token secret.

**Acceptance Criteria:**

- Health tokens are HMAC-signed
- Forged tokens (wrong signature) are rejected
- Expired tokens (>1 hour) are rejected
- Valid tokens pass validation
- New test: valid token passes
- New test: tampered token is rejected
- New test: expired token is rejected
- Existing tests pass

---

### UX-4706: Bridge Gateway Tool Loop to MCP Tools

**Priority:** P1
**Type:** Architecture
**Files:**

- `crates/brainiak-gateway/src/tools/production_registry.rs`
- `crates/brainiak-gateway/src/tools/executor.rs`
- `crates/brainiak-gateway/src/pipeline/mod.rs`

**Description:**

The gateway pipeline only uses 5 gateway tools. LLMs using the gateway cannot call `search_workspace`, `find_symbol`, `write_file`, `outline_module`, `run_health_checks`, etc.

Add high-value MCP tools to the gateway production registry:

```rust
pub fn build_production_registry() -> ToolRegistry {
    let mut registry = ToolRegistry::new();

    // Existing gateway tools
    registry.register(read_file_def());
    registry.register(grep_search_def());
    registry.register(list_dir_def());
    registry.register(apply_patch_def());
    registry.register(run_command_def());

    // NEW: Bridge to MCP tools
    registry.register(write_file_def());
    registry.register(search_workspace_def());
    registry.register(find_symbol_def());
    registry.register(outline_module_def());
    registry.register(run_health_checks_def());
    registry.register(preview_patch_def());
    registry.register(git_status_def());

    registry
}
```

For each bridged tool, the executor delegates to the MCP tool handler:

```rust
fn exec_search_workspace(&self, args: &Value, workspace_root: &Path) -> Result<ToolResult, ExecutionError> {
    // Convert gateway args to MCP ToolRequest format
    let request = ToolRequest::from_json(args)?;
    // Call MCP search_workspace handler
    let response = brainiak_mcp::tools::search::search_workspace_sync(&request, ...)?;
    Ok(ToolResult::from_mcp_response(response))
}
```

**Acceptance Criteria:**

- Gateway exposes 12 tools (5 existing + 7 bridged)
- Bridged tools delegate to MCP handlers
- LLM can call `search_workspace`, `find_symbol`, `write_file`, etc. through the gateway
- Parameter schemas match MCP schemas
- New test: gateway can dispatch bridged tools
- Existing tests pass

---

### UX-4707: Wire YAML Profiles into Pipeline

**Priority:** P2
**Type:** Architecture
**Files:**

- `crates/brainiak-gateway/src/tools/registry.rs`
- `crates/brainiak-gateway/src/tools/profiles.rs`
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/config.rs`

**Description:**

`ToolProfileConfig` and `ProfileManager` in `profiles.rs` are fully implemented but never wired into the pipeline. `ToolProfile::allowed_tools()` is hardcoded. The `--profiles` CLI flag has no runtime effect.

Wire YAML profiles:

1. Load profile config at startup:

```rust
// In GatewayPipeline::new()
let profile_config = if let Some(path) = &config.profiles_path {
    ToolProfileConfig::load_from_file(Path::new(path))?
} else {
    ToolProfileConfig::default()
};
```

2. Replace hardcoded `allowed_tools()` with YAML-driven lookup:

```rust
impl ToolProfile {
    pub fn allowed_tools(&self, config: &ToolProfileConfig) -> Vec<String> {
        let profile_name = match self {
            ToolProfile::Readonly => "readonly",
            ToolProfile::Coder => "coder",
            ToolProfile::Troubleshooter => "troubleshooter",
        };
        config.get_tools(profile_name)
            .cloned()
            .unwrap_or_else(|| self.default_allowed_tools())
    }
}
```

3. Update pipeline to use YAML profiles:

```rust
fn select_tool_profile(&self, ...) -> ToolProfile {
    let profile = ...;
    let allowed = profile.allowed_tools(&self.profile_config);
    // Filter registry by allowed tools
}
```

4. Provide default YAML:

```yaml
# brainiak.profiles.yaml
profiles:
  readonly:
    - read_file
    - grep_search
    - list_dir
    - search_workspace
    - find_symbol
    - outline_module
  coder:
    - read_file
    - grep_search
    - list_dir
    - write_file
    - apply_patch
    - preview_patch
    - search_workspace
    - find_symbol
    - outline_module
    - run_health_checks
    - run_command
  troubleshooter:
    - read_file
    - grep_search
    - list_dir
    - run_command
    - run_health_checks
    - git_status
```

**Acceptance Criteria:**

- `--profiles` flag loads YAML profile config
- Tool filtering uses YAML-defined profiles
- Default profiles are provided when no YAML is loaded
- Hardcoded `allowed_tools()` is replaced with YAML-driven lookup
- New test: custom YAML profile filters tools correctly
- New test: default profiles work without YAML
- Existing tests pass

---

## 4. Acceptance Criteria

```
run_command only executes allowlisted commands.
Path traversal handles symlinks, UNC, case-insensitivity, ADS.
MCP file tools enforce workspace root boundary.
20+ credential file patterns are blocked.
Health tokens are HMAC-signed.
Gateway exposes 12 tools (5 + 7 bridged from MCP).
YAML profiles control tool filtering at runtime.
All 1000+ existing tests still pass.
Health check: 7/7 gates pass.
```

---

## 5. Definition of Done

- [ ] UX-4701: Command allowlist implemented
- [ ] UX-4702: Path traversal hardened (symlinks, UNC, case, ADS)
- [ ] UX-4703: MCP file tools enforce workspace root
- [ ] UX-4704: Secret policy patterns expanded (20+)
- [ ] UX-4705: HMAC-signed health tokens
- [ ] UX-4706: Gateway bridges to 7 MCP tools
- [ ] UX-4707: YAML profiles wired into pipeline
- [ ] All tests pass
- [ ] Health check: 7/7 gates pass
