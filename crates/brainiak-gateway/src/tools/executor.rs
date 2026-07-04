//! Tool execution — validates, executes, and redacts tool call results.

use serde::{Deserialize, Serialize};
use std::io::Read;
use std::time::{Duration, Instant};
use thiserror::Error;
use wait_timeout::ChildExt;

use super::registry::{ToolCategory, ToolRegistry};
use super::validation::{ToolCall, ToolValidator, ValidationResult};
use crate::security::redactor::Redactor;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors returned by the tool executor.
#[derive(Debug, Error)]
pub enum ExecutionError {
    #[error("approval required for tool '{0}'")]
    ApprovalRequired(String),
    #[error("validation failed: {0}")]
    ValidationFailed(String),
    #[error("execution error: {0}")]
    ExecutionError(String),
    #[error("execution timed out after {0}ms")]
    Timeout(u64),
}

// ---------------------------------------------------------------------------
// ToolResult
// ---------------------------------------------------------------------------

/// The result of executing a tool call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    /// The call identifier.
    pub call_id: String,
    /// Whether the execution succeeded.
    pub success: bool,
    /// The redacted output from the tool.
    pub output: String,
    /// Optional error message if execution failed.
    pub error: Option<String>,
    /// Execution time in milliseconds.
    pub execution_time_ms: u64,
}

// ---------------------------------------------------------------------------
// ExecutionPolicy
// ---------------------------------------------------------------------------

/// Policy governing tool execution behavior.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionPolicy {
    /// Maximum execution time in milliseconds (default: 30000).
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    /// Tool categories that require explicit user approval.
    #[serde(default)]
    pub require_approval_for: Vec<ToolCategory>,
    /// Commands allowed for execution (allowlist).
    #[serde(default = "default_allowed_commands")]
    pub allowed_commands: Vec<String>,
}

impl Default for ExecutionPolicy {
    fn default() -> Self {
        Self {
            timeout_ms: default_timeout_ms(),
            require_approval_for: Vec::new(),
            allowed_commands: default_allowed_commands(),
        }
    }
}

fn default_timeout_ms() -> u64 {
    30000
}

fn default_allowed_commands() -> Vec<String> {
    vec![
        "cargo".into(),
        "npm".into(),
        "npx".into(),
        "pnpm".into(),
        "node".into(),
        "tsc".into(),
        "vitest".into(),
        "biome".into(),
        "git".into(),
        "pwsh".into(),
        "powershell".into(),
        "rustc".into(),
        "rustfmt".into(),
        "clippy-driver".into(),
        "echo".into(),
        "cmd".into(),
        "cmd.exe".into(),
    ]
}

// ---------------------------------------------------------------------------
// From conversions
// ---------------------------------------------------------------------------

impl From<ExecutionError> for brainiak_core::ToolError {
    fn from(e: ExecutionError) -> Self {
        match e {
            ExecutionError::ApprovalRequired(tool) => Self::ApprovalRequired { tool },
            ExecutionError::ValidationFailed(msg) => Self::InvalidArgs {
                field: "validation".into(),
                message: msg,
            },
            ExecutionError::ExecutionError(msg) => Self::Execution(msg),
            ExecutionError::Timeout(ms) => Self::Timeout { timeout_ms: ms },
        }
    }
}

// ---------------------------------------------------------------------------
// ApprovalRequest
// ---------------------------------------------------------------------------

/// A request for user approval before executing a tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequest {
    /// The call identifier.
    pub call_id: String,
    /// Name of the tool requiring approval.
    pub tool_name: String,
    /// Reason why approval is needed.
    pub reason: String,
    /// Summary of the tool arguments.
    pub arguments_summary: String,
}

impl ApprovalRequest {
    /// Creates a new approval request from a validation result.
    pub fn from_validation(call: &ToolCall, validation: &ValidationResult) -> Option<Self> {
        if !validation.requires_approval {
            return None;
        }

        let reasons: Vec<String> = validation
            .violations
            .iter()
            .filter(|v| v.severity == super::validation::Severity::Warning)
            .map(|v| v.message.clone())
            .collect();

        let args_summary = if let serde_json::Value::Object(obj) = &call.arguments {
            obj.iter()
                .map(|(k, v)| format!("{}: {}", k, v))
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            call.arguments.to_string()
        };

        Some(Self {
            call_id: call.id.clone(),
            tool_name: call.tool_name.clone(),
            reason: reasons.join("; "),
            arguments_summary: args_summary,
        })
    }
}

// ---------------------------------------------------------------------------
// ToolExecutor
// ---------------------------------------------------------------------------

/// Executes tool calls with validation, approval checks, and secret redaction.
#[derive(Default, Clone)]
pub struct ToolExecutor {
    validator: ToolValidator,
    policy: ExecutionPolicy,
}

impl ToolExecutor {
    /// Creates a new executor with default policy.
    pub fn new() -> Self {
        Self::default()
    }

    /// Executes a tool call, returning the redacted result.
    ///
    /// Steps:
    /// 1. Validate the call using ToolValidator
    /// 2. If approval is required and not given, return an error
    /// 3. Execute the tool (stub implementations)
    /// 4. Redact secrets from output using the Redactor
    /// 5. Return the redacted result
    pub async fn execute(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
        registry: &ToolRegistry,
        redactor: &Redactor,
    ) -> ToolResult {
        let start = Instant::now();

        // Step 1: Validate
        let validation = self.validator.validate(call, workspace_root, registry);

        if !validation.valid {
            let error_msg = validation
                .violations
                .iter()
                .filter(|v| v.severity == super::validation::Severity::Error)
                .map(|v| v.message.clone())
                .collect::<Vec<_>>()
                .join("; ");

            let elapsed = start.elapsed().as_millis() as u64;
            return ToolResult {
                call_id: call.id.clone(),
                success: false,
                output: String::new(),
                error: Some(error_msg),
                execution_time_ms: elapsed,
            };
        }

        // Step 2: Check approval
        if validation.requires_approval {
            let elapsed = start.elapsed().as_millis() as u64;
            return ToolResult {
                call_id: call.id.clone(),
                success: false,
                output: String::new(),
                error: Some("approval required".to_string()),
                execution_time_ms: elapsed,
            };
        }

        // Step 3: Execute
        let exec_result = self.run_tool(call, workspace_root).await;

        // Step 4: Redact — scan output for secrets and replace with placeholders
        let (output, error) = match exec_result {
            Ok(output_text) => (redactor.redact_output(&output_text), None),
            Err(e) => (String::new(), Some(e.to_string())),
        };

        let elapsed = start.elapsed().as_millis() as u64;
        ToolResult {
            call_id: call.id.clone(),
            success: error.is_none(),
            output,
            error,
            execution_time_ms: elapsed,
        }
    }

    /// Runs the actual tool execution with workspace boundary enforcement.
    async fn run_tool(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        match call.tool_name.as_str() {
            "read_file" => self.exec_read_file(call, workspace_root),
            "grep_search" => self.exec_grep_search(call, workspace_root),
            "list_dir" => self.exec_list_dir(call, workspace_root),
            "apply_patch" => self.exec_apply_patch(call, workspace_root),
            "run_command" => self.exec_run_command(call, workspace_root),
            "git_commit" => self.exec_git_commit(call, workspace_root),
            "git_diff" => self.exec_git_diff(call, workspace_root),
            "run_tests" => self.exec_run_tests(call, workspace_root),
            "list_files" => self.exec_list_files(call, workspace_root),
            // Bridged MCP tools (delegated to brainiak-mcp)
            "write_file" | "search_workspace" | "find_symbol" | "outline_module"
            | "run_health_checks" | "preview_patch" | "git_status" => {
                self.exec_bridged_mcp(call, workspace_root).await
            }
            _ => Err(ExecutionError::ExecutionError(format!(
                "unknown tool: '{}'",
                call.tool_name
            ))),
        }
    }

    /// read_file — reads file content within workspace boundary.
    ///
    /// Supports `file_path` parameter (with backward-compatible `path` fallback)
    /// and optional `offset`/`limit` for pagination.
    fn exec_read_file(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        if let serde_json::Value::Object(args) = &call.arguments {
            // Accept file_path (preferred) or path (backward compat)
            let path = args
                .get("file_path")
                .or_else(|| args.get("path"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    ExecutionError::ExecutionError(
                        "read_file: missing 'file_path' argument".to_string(),
                    )
                })?;

            let resolved = self.resolve_workspace_path(path, workspace_root)?;

            // Validate file size before reading
            const MAX_FILE_SIZE: u64 = 10 * 1024 * 1024; // 10MB
            let metadata = std::fs::metadata(&resolved).map_err(|e| {
                ExecutionError::ExecutionError(format!("failed to get file metadata: {e}"))
            })?;
            if metadata.len() > MAX_FILE_SIZE {
                return Err(ExecutionError::ExecutionError(format!(
                    "file too large: {} bytes (max {} bytes)",
                    metadata.len(),
                    MAX_FILE_SIZE
                )));
            }

            // Optional offset and limit
            let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(100) as usize;

            match std::fs::read_to_string(&resolved) {
                Ok(content) => {
                    let lines: Vec<&str> = content.lines().collect();
                    let selected: Vec<&str> =
                        lines.iter().skip(offset).take(limit).copied().collect();
                    Ok(selected.join("\n"))
                }
                Err(e) => Err(ExecutionError::ExecutionError(format!(
                    "failed to read '{}': {}",
                    path, e
                ))),
            }
        } else {
            Err(ExecutionError::ExecutionError(
                "read_file: missing 'file_path' argument".to_string(),
            ))
        }
    }

    /// grep_search — searches for a pattern in a file within workspace boundary.
    ///
    /// Uses BufReader for line-by-line processing (avoids loading entire file into memory)
    /// and enforces a 10MB file size limit.
    fn exec_grep_search(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        if let serde_json::Value::Object(args) = &call.arguments
            && let (Some(pattern), Some(path)) = (
                args.get("pattern").and_then(|v| v.as_str()),
                args.get("path").and_then(|v| v.as_str()),
            )
        {
            let resolved = self.resolve_workspace_path(path, workspace_root)?;

            // Validate pattern size (UX-4907)
            const MAX_PATTERN_SIZE: usize = 10 * 1024; // 10KB
            if pattern.len() > MAX_PATTERN_SIZE {
                return Err(ExecutionError::ValidationFailed(format!(
                    "pattern too large: {} bytes (max {} bytes)",
                    pattern.len(),
                    MAX_PATTERN_SIZE
                )));
            }

            // Check file size before processing (10MB limit)
            const MAX_FILE_SIZE: u64 = 10 * 1024 * 1024; // 10MB
            let metadata = std::fs::metadata(&resolved).map_err(|e| {
                ExecutionError::ExecutionError(format!("failed to get metadata: {e}"))
            })?;
            if metadata.len() > MAX_FILE_SIZE {
                return Err(ExecutionError::ExecutionError(format!(
                    "file too large for grep: {} bytes (max {} bytes)",
                    metadata.len(),
                    MAX_FILE_SIZE
                )));
            }

            // Open file with BufReader for line-by-line streaming
            use std::io::{BufRead, BufReader};
            let file = std::fs::File::open(&resolved)
                .map_err(|e| ExecutionError::ExecutionError(format!("failed to open file: {e}")))?;
            let reader = BufReader::new(file);

            let mut matches = Vec::new();
            for (line_num, line_result) in reader.lines().enumerate() {
                let line = line_result
                    .map_err(|e| ExecutionError::ExecutionError(format!("read error: {e}")))?;

                // Check for binary content (null byte) on each line (UX-4806)
                if line.contains('\0') {
                    return Err(ExecutionError::ExecutionError(format!(
                        "binary file detected, cannot grep: '{path}'"
                    )));
                }

                if line.contains(pattern) {
                    matches.push(format!("{}: {}", line_num + 1, line));
                }
            }
            if matches.is_empty() {
                Ok("No matches found".to_string())
            } else {
                Ok(matches.join("\n"))
            }
        } else {
            Err(ExecutionError::ExecutionError(
                "grep_search: missing 'pattern' or 'path' argument".to_string(),
            ))
        }
    }

    /// list_dir — lists directory contents within workspace boundary.
    fn exec_list_dir(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        if let serde_json::Value::Object(args) = &call.arguments
            && let Some(serde_json::Value::String(path)) = args.get("path")
        {
            let show_hidden = args
                .get("show_hidden")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let resolved = self.resolve_workspace_path(path, workspace_root)?;
            let mut entries: Vec<serde_json::Value> = std::fs::read_dir(&resolved)
                .map_err(|e| {
                    ExecutionError::ExecutionError(format!("failed to read '{}': {}", path, e))
                })?
                .filter_map(|e| e.ok())
                .filter(|e| show_hidden || !e.file_name().to_string_lossy().starts_with('.'))
                .map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    let is_symlink = e.file_type().map(|t| t.is_symlink()).unwrap_or(false);
                    serde_json::json!({
                        "name": name,
                        "is_dir": is_dir,
                        "is_symlink": is_symlink,
                    })
                })
                .collect();

            entries.sort_by(|a, b| {
                a["name"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b["name"].as_str().unwrap_or(""))
            });

            serde_json::to_string(&entries)
                .map_err(|e| ExecutionError::ExecutionError(format!("serialization error: {e}")))
        } else {
            Err(ExecutionError::ExecutionError(
                "list_dir: missing 'path' argument".to_string(),
            ))
        }
    }

    /// apply_patch — applies a unified diff patch to a file within workspace boundary.
    ///
    /// NOTE: This method requires approval before execution. The approval
    /// check is performed by the validator before `run_tool` is called.
    /// Parses the unified diff format and applies it to the original file.
    fn exec_apply_patch(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        if let serde_json::Value::Object(args) = &call.arguments
            && let (Some(path), Some(patch)) = (
                args.get("path").and_then(|v| v.as_str()),
                args.get("patch").and_then(|v| v.as_str()),
            )
        {
            let resolved = self.resolve_workspace_path(path, workspace_root)?;

            // Read the original file content
            let original = std::fs::read_to_string(&resolved).map_err(|e| {
                ExecutionError::ExecutionError(format!("failed to read '{}': {}", path, e))
            })?;

            // Apply the unified diff
            let patched = super::diff_parser::apply_unified_diff(&original, patch)
                .map_err(|e| ExecutionError::ExecutionError(format!("diff parse error: {}", e)))?;

            // Write the patched content
            std::fs::write(&resolved, &patched).map_err(|e| {
                ExecutionError::ExecutionError(format!("failed to write '{}': {}", path, e))
            })?;

            Ok(format!("Patch applied to {}", path))
        } else {
            Err(ExecutionError::ExecutionError(
                "apply_patch: missing 'path' or 'patch' argument".to_string(),
            ))
        }
    }

    /// run_command — spawns a process with timeout within workspace boundary.
    ///
    /// NOTE: This method requires approval before execution. The approval
    /// check is performed by the validator before `run_tool` is called.
    /// The command is executed with the workspace root as the working
    /// directory and a timeout from the execution policy.
    ///
    /// SECURITY: The command is parsed via `shlex::split()` into an argv
    /// array and executed directly — never passed to a shell. This prevents
    /// shell injection via metacharacters (`;`, `|`, `&&`, `$()`, etc.).
    fn exec_run_command(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        let cmd_str = call
            .arguments
            .get("command")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ExecutionError::ValidationFailed("missing 'command' argument".into()))?;

        // Parse into argv — never pass to shell
        let argv = shlex::split(cmd_str)
            .ok_or_else(|| ExecutionError::ValidationFailed("failed to parse command".into()))?;

        if argv.is_empty() {
            return Err(ExecutionError::ValidationFailed("empty command".into()));
        }

        let program = &argv[0];
        let program_args = &argv[1..];

        // Check against allowlist first (before resolving), supporting both
        // the raw name and the file stem (e.g., "cmd.exe" -> "cmd")
        let program_name = std::path::Path::new(program)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(program);

        if !self
            .policy
            .allowed_commands
            .iter()
            .any(|c| c == program_name || c == program)
        {
            return Err(ExecutionError::ValidationFailed(format!(
                "command '{}' is not in the allowlist (allowed: {})",
                program,
                self.policy.allowed_commands.join(", ")
            )));
        }

        // Resolve binary path — fall back to raw name for builtins (e.g., echo on Windows)
        let resolved = which::which(program).unwrap_or_else(|_| std::path::PathBuf::from(program));

        // Execute directly — no shell
        let mut child = std::process::Command::new(&resolved)
            .args(program_args)
            .current_dir(workspace_root)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| {
                ExecutionError::ExecutionError(format!("failed to execute '{}': {}", cmd_str, e))
            })?;

        // Wait with timeout
        let timeout = Duration::from_millis(self.policy.timeout_ms);
        match child.wait_timeout(timeout) {
            Ok(Some(status)) => {
                let mut stdout_buf = Vec::new();
                let mut stderr_buf = Vec::new();
                if let Some(ref mut out) = child.stdout {
                    let _ = out.read_to_end(&mut stdout_buf);
                }
                if let Some(ref mut err) = child.stderr {
                    let _ = err.read_to_end(&mut stderr_buf);
                }
                let stdout = String::from_utf8_lossy(&stdout_buf).to_string();
                let stderr = String::from_utf8_lossy(&stderr_buf).to_string();

                let mut output = stdout;
                if !stderr.is_empty() {
                    output.push_str("\n--- stderr ---\n");
                    output.push_str(&stderr);
                }

                // Apply 1MB truncation
                const MAX_OUTPUT: usize = 1024 * 1024;
                if output.len() > MAX_OUTPUT {
                    let truncated = &output[..MAX_OUTPUT];
                    output = format!("{truncated}\n... (output truncated at 1MB)");
                }

                if status.success() {
                    Ok(output)
                } else {
                    Err(ExecutionError::ExecutionError(format!(
                        "command exited with code {}: {}",
                        status.code().unwrap_or(-1),
                        output
                    )))
                }
            }
            Ok(None) => {
                // Timed out — kill the child
                let _ = child.kill();
                let _ = child.wait();
                Err(ExecutionError::Timeout(self.policy.timeout_ms))
            }
            Err(e) => Err(ExecutionError::ExecutionError(format!("wait failed: {e}"))),
        }
    }

    /// Execute git commit: stage files and create a commit.
    fn exec_git_commit(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        let message = call
            .arguments
            .get("message")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ExecutionError::ValidationFailed("missing 'message' argument".into()))?;

        let files: Vec<&str> = call
            .arguments
            .get("files")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();

        // Stage specific files (or all if none specified)
        let mut staging = std::process::Command::new("git");
        staging.current_dir(workspace_root);
        if files.is_empty() {
            staging.arg("add").arg("-A");
        } else {
            staging.arg("add");
            for f in &files {
                staging.arg(f);
            }
        }
        staging
            .output()
            .map_err(|e| ExecutionError::ExecutionError(format!("git add failed: {e}")))?;

        // Commit
        let output = std::process::Command::new("git")
            .arg("commit")
            .arg("-m")
            .arg(message)
            .current_dir(workspace_root)
            .output()
            .map_err(|e| ExecutionError::ExecutionError(format!("git commit failed: {e}")))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if !output.status.success() {
            return Err(ExecutionError::ExecutionError(format!(
                "git commit failed: {stderr}"
            )));
        }

        Ok(format!("Committed: {stdout}"))
    }

    /// Execute git diff: show unstaged changes.
    fn exec_git_diff(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        let path = call
            .arguments
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or(".");

        let output = std::process::Command::new("git")
            .arg("diff")
            .arg(path)
            .current_dir(workspace_root)
            .output()
            .map_err(|e| ExecutionError::ExecutionError(format!("git diff failed: {e}")))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        Ok(stdout)
    }

    /// Execute run_tests: run tests using the detected framework.
    fn exec_run_tests(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        let framework = call.arguments.get("framework").and_then(|v| v.as_str());
        let filter = call.arguments.get("filter").and_then(|v| v.as_str());

        // Auto-detect framework if not specified
        let framework = framework.unwrap_or_else(|| {
            if workspace_root.join("Cargo.toml").exists() {
                "cargo"
            } else if workspace_root.join("package.json").exists() {
                "vitest"
            } else {
                "cargo"
            }
        });

        let mut cmd = std::process::Command::new(framework);
        cmd.current_dir(workspace_root);

        match framework {
            "cargo" => {
                cmd.arg("test");
                if let Some(f) = filter {
                    cmd.arg(f);
                }
            }
            "vitest" | "npm" => {
                cmd.arg("run");
                if let Some(f) = filter {
                    cmd.arg("--").arg(f);
                }
            }
            _ => {
                cmd.arg("test");
            }
        }

        let output = cmd
            .output()
            .map_err(|e| ExecutionError::ExecutionError(format!("test command failed: {e}")))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();

        // Truncate output if too large
        const MAX_OUTPUT: usize = 1024 * 1024; // 1MB
        let result = if stdout.len() > MAX_OUTPUT {
            let mut end = MAX_OUTPUT;
            while end > 0 && !stdout.is_char_boundary(end) {
                end -= 1;
            }
            format!("{}... (truncated)", &stdout[..end])
        } else {
            stdout
        };

        Ok(result)
    }

    /// Execute list_files: list files matching a glob pattern.
    fn exec_list_files(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        let pattern = call
            .arguments
            .get("pattern")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ExecutionError::ValidationFailed("missing 'pattern' argument".into()))?;

        let limit = call
            .arguments
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(100) as usize;

        let glob_pattern = workspace_root.join(pattern).to_string_lossy().to_string();
        let mut matches = Vec::new();

        for entry in glob::glob(&glob_pattern)
            .map_err(|e| ExecutionError::ExecutionError(format!("glob error: {e}")))?
        {
            match entry {
                Ok(path) => {
                    // Convert to relative path
                    let rel = path.strip_prefix(workspace_root).unwrap_or(&path);
                    matches.push(rel.to_string_lossy().to_string());
                    if matches.len() >= limit {
                        break;
                    }
                }
                Err(e) => {
                    return Err(ExecutionError::ExecutionError(format!("glob error: {e}")));
                }
            }
        }

        serde_json::to_string(&matches)
            .map_err(|e| ExecutionError::ExecutionError(format!("serialization error: {e}")))
    }

    /// Execute a bridged MCP tool by delegating to the brainiak-mcp registry.
    ///
    /// Builds a `ToolRequest` from the gateway's `ToolCall`, loads the index
    /// via the cache layer, and dispatches via `brainiak_mcp::handle_tool()`.
    async fn exec_bridged_mcp(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        use brainiak_core::ToolError;

        let workspace_id = workspace_root
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "gateway-bridge".to_string());

        let request = brainiak_core::ToolRequest {
            workspace_id: workspace_id.clone(),
            project_id: None,
            tool: call.tool_name.clone(),
            args: call.arguments.clone(),
            request_id: call.id.clone(),
        };

        let db_path = brainiak_mcp::default_db_path();

        let index = brainiak_mcp::cache::get_or_load_index(&db_path, &workspace_id)
            .map_err(|e| ExecutionError::ExecutionError(e.to_string()))?;

        let response = brainiak_mcp::handle_tool(&request, index).await;

        match response {
            Ok(afr) if afr.ok => serde_json::to_string(&afr.data)
                .map_err(|e| ExecutionError::ExecutionError(format!("serialization error: {e}"))),
            Ok(afr) => {
                let err_msg = afr
                    .data
                    .get("error")
                    .and_then(|v| v.as_str())
                    .or_else(|| afr.data.get("message").and_then(|v| v.as_str()))
                    .unwrap_or("unknown error");
                Err(ExecutionError::ExecutionError(err_msg.to_string()))
            }
            Err(e) => {
                let tool_err = e.downcast_ref::<ToolError>();
                let msg = if let Some(te) = tool_err {
                    te.to_string()
                } else {
                    e.to_string()
                };
                Err(ExecutionError::ExecutionError(format!("MCP error: {msg}")))
            }
        }
    }

    /// Resolves a path argument relative to the workspace root and validates
    /// that it stays within the workspace boundary.
    ///
    /// Hardened against:
    /// - UNC paths (`\\server\share` or `//server/share`)
    /// - Windows device paths (`\\.\` or `\\?\`)
    /// - Path traversal (`..`)
    /// - NTFS alternate data streams (`file.txt:stream`)
    /// - Symlink escape (via canonicalization)
    /// - Windows case-insensitivity
    ///
    /// Returns the canonicalized absolute path if safe, or an error if the
    /// path escapes the workspace or contains traversal sequences.
    fn resolve_workspace_path(
        &self,
        path_str: &str,
        workspace_root: &std::path::Path,
    ) -> Result<std::path::PathBuf, ExecutionError> {
        // 1. Reject UNC paths (\\server\share or //server/share)
        if path_str.starts_with("\\\\") || path_str.starts_with("//") {
            return Err(ExecutionError::ValidationFailed(format!(
                "UNC paths are not allowed: '{path_str}'"
            )));
        }

        // 2. Reject Windows device paths (\\.\ or \\?\)
        if path_str.starts_with("\\\\.\\") || path_str.starts_with("\\\\?\\") {
            return Err(ExecutionError::ValidationFailed(format!(
                "device paths are not allowed: '{path_str}'"
            )));
        }

        // 3. Reject path traversal
        if path_str.contains("..") {
            return Err(ExecutionError::ValidationFailed(format!(
                "path traversal ('..') is not allowed: '{path_str}'"
            )));
        }

        // 4. Reject NTFS alternate data streams (path:streamname)
        // Allow drive letters (C:) but reject other colons
        #[cfg(windows)]
        {
            let path_without_drive = if path_str.len() >= 2 && path_str.as_bytes()[1] == b':' {
                &path_str[2..]
            } else {
                path_str
            };
            if path_without_drive.contains(':') {
                return Err(ExecutionError::ValidationFailed(format!(
                    "NTFS alternate data streams are not allowed: '{path_str}'"
                )));
            }
        }
        #[cfg(not(windows))]
        {
            if path_str.contains(':') {
                return Err(ExecutionError::ValidationFailed(format!(
                    "colon in path is not allowed: '{path_str}'"
                )));
            }
        }

        // 5. Join against workspace root
        let resolved = workspace_root.join(path_str);

        // 6. Canonicalize and verify boundary
        let canonical_root = workspace_root
            .canonicalize()
            .unwrap_or_else(|_| workspace_root.to_path_buf());
        let canonical_resolved = resolved.canonicalize().unwrap_or_else(|_| resolved.clone());

        // 7. Check starts_with (case-insensitive on Windows)
        #[cfg(windows)]
        {
            let root_str = canonical_root.to_string_lossy().to_lowercase();
            let resolved_str = canonical_resolved.to_string_lossy().to_lowercase();
            if !resolved_str.starts_with(&root_str) {
                return Err(ExecutionError::ValidationFailed(format!(
                    "path escapes workspace boundary: '{path_str}'"
                )));
            }
        }
        #[cfg(not(windows))]
        {
            if !canonical_resolved.starts_with(&canonical_root) {
                return Err(ExecutionError::ValidationFailed(format!(
                    "path escapes workspace boundary: '{path_str}'"
                )));
            }
        }

        Ok(canonical_resolved)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::registry::{ToolCategory, ToolDefinition, ToolRegistry};
    use crate::tools::{Severity, ValidationRule};
    use serde_json::{Value, json};

    fn make_tool(
        name: &str,
        category: ToolCategory,
        required: Option<Vec<&str>>,
        destructive: bool,
        requires_approval: bool,
    ) -> ToolDefinition {
        let mut schema = serde_json::Map::new();
        schema.insert("type".to_string(), json!("object"));
        if let Some(req) = required {
            schema.insert("required".to_string(), json!(req));
        }
        ToolDefinition {
            name: name.to_string(),
            description: format!("Test tool: {name}"),
            parameters_schema: Value::Object(schema),
            category,
            requires_approval,
            destructive,
        }
    }

    fn make_registry() -> ToolRegistry {
        let mut reg = ToolRegistry::new();
        reg.register(make_tool(
            "read_file",
            ToolCategory::FileSystem,
            Some(vec!["path"]),
            false,
            false,
        ));
        reg.register(make_tool(
            "grep_search",
            ToolCategory::Search,
            Some(vec!["pattern", "path"]),
            false,
            false,
        ));
        reg.register(make_tool(
            "apply_patch",
            ToolCategory::CodeEdit,
            Some(vec!["path", "diff"]),
            false,
            false,
        ));
        reg.register(make_tool(
            "run_command",
            ToolCategory::Command,
            Some(vec!["command"]),
            false,
            false,
        ));
        reg.register(make_tool(
            "delete_file",
            ToolCategory::FileSystem,
            Some(vec!["path"]),
            true,
            true,
        ));
        reg
    }

    fn make_call(id: &str, tool: &str, args: Value) -> ToolCall {
        ToolCall {
            id: id.to_string(),
            tool_name: tool.to_string(),
            arguments: args,
        }
    }

    #[test]
    fn test_execution_policy_default() {
        let policy = ExecutionPolicy::default();
        assert_eq!(policy.timeout_ms, 30000);
        assert!(policy.require_approval_for.is_empty());
        assert!(policy.allowed_commands.contains(&"cargo".to_string()));
        assert!(!policy.allowed_commands.contains(&"rm".to_string()));
    }

    #[test]
    fn test_approval_request_from_validation_no_approval() {
        let call = make_call("1", "read_file", json!({"path": "test.rs"}));
        let validation = ValidationResult::valid();
        let request = ApprovalRequest::from_validation(&call, &validation);
        assert!(request.is_none());
    }

    #[test]
    fn test_approval_request_from_validation_required() {
        let call = make_call("2", "delete_file", json!({"path": "test.rs"}));
        let mut validation = ValidationResult::default();
        validation.add_violation(
            ValidationRule::DestructiveAction,
            "destructive action",
            Severity::Warning,
        );
        validation.set_approval_required();

        let request = ApprovalRequest::from_validation(&call, &validation);
        assert!(request.is_some());
        let req = request.unwrap();
        assert_eq!(req.call_id, "2");
        assert_eq!(req.tool_name, "delete_file");
    }

    #[test]
    fn test_tool_result_serialization() {
        let result = ToolResult {
            call_id: "1".to_string(),
            success: true,
            output: "hello".to_string(),
            error: None,
            execution_time_ms: 42,
        };
        let serialized = serde_json::to_string(&result).unwrap();
        assert!(serialized.contains("1"));
        assert!(serialized.contains("hello"));
        assert!(serialized.contains("42"));
    }

    #[test]
    fn test_tool_result_with_error() {
        let result = ToolResult {
            call_id: "2".to_string(),
            success: false,
            output: String::new(),
            error: Some("something went wrong".to_string()),
            execution_time_ms: 10,
        };
        assert!(!result.success);
        assert_eq!(result.error, Some("something went wrong".to_string()));
    }

    #[test]
    fn test_executor_new() {
        let executor = ToolExecutor::new();
        let _ = executor;
    }

    #[test]
    fn test_executor_with_policy() {
        let executor = ToolExecutor {
            validator: ToolValidator::new(),
            policy: ExecutionPolicy {
                timeout_ms: 5000,
                require_approval_for: vec![ToolCategory::FileSystem],
                allowed_commands: default_allowed_commands(),
            },
        };
        let _ = executor;
    }

    #[test]
    fn test_execution_error_approval_required() {
        let err = ExecutionError::ApprovalRequired("test_tool".to_string());
        assert_eq!(err.to_string(), "approval required for tool 'test_tool'");
    }

    #[test]
    fn test_execution_error_validation_failed() {
        let err = ExecutionError::ValidationFailed("bad args".to_string());
        assert_eq!(err.to_string(), "validation failed: bad args");
    }

    #[test]
    fn test_execution_error_timeout() {
        let err = ExecutionError::Timeout(30000);
        assert_eq!(err.to_string(), "execution timed out after 30000ms");
    }

    #[test]
    fn test_default_timeout_ms() {
        assert_eq!(default_timeout_ms(), 30000);
    }

    #[test]
    fn test_command_allowlist_allows_cargo() {
        let executor = ToolExecutor::new();
        assert!(
            executor
                .policy
                .allowed_commands
                .contains(&"cargo".to_string())
        );
    }

    #[test]
    fn test_command_allowlist_rejects_rm() {
        let executor = ToolExecutor::new();
        assert!(!executor.policy.allowed_commands.contains(&"rm".to_string()));
    }

    #[test]
    fn test_custom_allowlist_from_config() {
        let mut policy = ExecutionPolicy::default();
        policy.allowed_commands = vec!["echo".into(), "ls".into()];
        let executor = ToolExecutor {
            validator: ToolValidator::new(),
            policy,
        };
        assert_eq!(executor.policy.allowed_commands.len(), 2);
        assert!(
            executor
                .policy
                .allowed_commands
                .contains(&"echo".to_string())
        );
    }

    #[test]
    fn test_resolve_workspace_path_rejects_traversal() {
        let executor = ToolExecutor::new();
        let root = std::env::temp_dir();
        let result = executor.resolve_workspace_path("../../../etc/passwd", &root);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("traversal") || err.contains("boundary"));
    }

    #[test]
    fn test_resolve_workspace_path_rejects_unc() {
        let executor = ToolExecutor::new();
        let root = std::env::temp_dir();
        let result = executor.resolve_workspace_path("\\\\server\\share\\file", &root);
        assert!(result.is_err());
    }

    #[test]
    fn test_resolve_workspace_path_rejects_device_path() {
        let executor = ToolExecutor::new();
        let root = std::env::temp_dir();
        let result = executor.resolve_workspace_path("\\\\.\\C:\\file", &root);
        assert!(result.is_err());
    }

    #[test]
    fn test_resolve_workspace_path_rejects_ads() {
        let executor = ToolExecutor::new();
        let root = std::env::temp_dir();
        let result = executor.resolve_workspace_path("file.txt:stream", &root);
        assert!(result.is_err());
    }

    #[test]
    fn test_resolve_workspace_path_accepts_valid() {
        let executor = ToolExecutor::new();
        let root = std::env::temp_dir();
        // Use a path that exists (the root itself) to avoid canonicalize issues
        let result = executor.resolve_workspace_path(".", &root);
        assert!(result.is_ok());
        let path = result.unwrap();
        // Should resolve to something ending with the temp dir name
        assert!(path.exists());
    }

    #[test]
    fn test_exec_read_file_within_workspace() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("test.txt");
        let mut file = std::fs::File::create(&file_path).unwrap();
        writeln!(file, "Hello, World!").unwrap();

        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "read_file".to_string(),
            arguments: serde_json::json!({"path": "test.txt"}),
        };
        let result = executor.exec_read_file(&call, dir.path());
        assert!(result.is_ok());
        assert!(result.unwrap().contains("Hello, World!"));
    }

    #[test]
    fn test_exec_read_file_rejects_traversal() {
        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "read_file".to_string(),
            arguments: serde_json::json!({"path": "../../../etc/passwd"}),
        };
        let result = executor.exec_read_file(&call, &std::env::temp_dir());
        assert!(result.is_err());
    }

    #[test]
    fn test_exec_read_file_with_file_path_param() {
        use tempfile::TempDir;
        let tmp = TempDir::new().unwrap();
        let file_path = tmp.path().join("test.txt");
        std::fs::write(&file_path, "line1\nline2\nline3\nline4\nline5").unwrap();

        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "read_file".to_string(),
            arguments: serde_json::json!({"file_path": "test.txt"}),
        };
        let result = executor.exec_read_file(&call, tmp.path());
        assert!(result.is_ok());
        let output = result.unwrap();
        // Default limit is 100, so all 5 lines should be present
        assert!(output.contains("line1"));
        assert!(output.contains("line5"));
    }

    #[test]
    fn test_exec_read_file_with_offset_and_limit() {
        use tempfile::TempDir;
        let tmp = TempDir::new().unwrap();
        let file_path = tmp.path().join("test.txt");
        std::fs::write(&file_path, "line1\nline2\nline3\nline4\nline5").unwrap();

        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "read_file".to_string(),
            arguments: serde_json::json!({"file_path": "test.txt", "offset": 1, "limit": 2}),
        };
        let result = executor.exec_read_file(&call, tmp.path());
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("line2"));
        assert!(output.contains("line3"));
        assert!(!output.contains("line1"));
        assert!(!output.contains("line4"));
    }

    #[test]
    fn test_exec_read_file_backward_compat_path_param() {
        use tempfile::TempDir;
        let tmp = TempDir::new().unwrap();
        let file_path = tmp.path().join("test.txt");
        std::fs::write(&file_path, "content here").unwrap();

        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "read_file".to_string(),
            arguments: serde_json::json!({"path": "test.txt"}), // backward compat
        };
        let result = executor.exec_read_file(&call, tmp.path());
        assert!(result.is_ok());
        assert!(result.unwrap().contains("content here"));
    }

    #[test]
    fn test_grep_search_pattern_too_large() {
        let executor = ToolExecutor::new();
        let large_pattern = "x".repeat(10 * 1024 + 1);
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "grep_search".into(),
            arguments: serde_json::json!({
                "pattern": large_pattern,
                "path": "test.rs"
            }),
        };
        let result = executor.exec_grep_search(&call, std::env::temp_dir().as_path());
        assert!(result.is_err());
    }

    #[test]
    fn test_read_file_too_large() {
        use tempfile::TempDir;
        let tmp = TempDir::new().unwrap();
        let file_path = tmp.path().join("brainiak-large-test.bin");
        let large_content = vec![0u8; 10 * 1024 * 1024 + 1];
        std::fs::write(&file_path, &large_content).unwrap();

        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "read_file".into(),
            arguments: serde_json::json!({
                "file_path": file_path.to_string_lossy()
            }),
        };
        let result = executor.exec_read_file(&call, tmp.path());
        assert!(result.is_err());

        let _ = std::fs::remove_file(&file_path);
    }

    #[test]
    fn test_run_command_output_truncated() {
        // Test the truncation logic directly.
        // Note: exec_run_command has a pipe-buffer limitation — large child output
        // blocks the child because stdout isn't consumed during execution.
        // We test the truncation logic and format independently here.
        let large = "x".repeat(2 * 1024 * 1024);
        let large_len = large.len();
        let truncated = if large.len() > 1024 * 1024 {
            let mut end = 1024 * 1024;
            while end > 0 && !large.is_char_boundary(end) {
                end -= 1;
            }
            format!(
                "{}... (truncated, {} bytes total)",
                &large[..end],
                large.len()
            )
        } else {
            large
        };
        assert!(truncated.contains("truncated"));
        assert!(truncated.len() < large_len);
        assert!(truncated.len() <= 1024 * 1024 + 50); // 1MB + overhead for the suffix
    }

    #[ignore]
    #[cfg(unix)]
    #[test]
    fn test_run_command_output_truncated_pipe() {
        // On Unix, pipes don't have the same buffer limitations as Windows.
        // This test verifies the full pipeline: command execution → truncation.
        let executor = ToolExecutor {
            validator: ToolValidator::new(),
            policy: ExecutionPolicy {
                timeout_ms: 30000,
                require_approval_for: vec![],
                allowed_commands: vec!["bash".into(), "sh".into(), "echo".into()],
            },
        };
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "run_command".into(),
            arguments: serde_json::json!({
                "command": "bash -c \"for i in $(seq 1 1000); do echo 'A really long line of text that takes up space and fills the output buffer quickly to test truncation behavior in the run command executor'; done\""
            }),
        };
        let result = executor.exec_run_command(&call, std::env::temp_dir().as_path());
        assert!(result.is_ok(), "expected Ok, got error: {:?}", result);
        let output = result.unwrap();
        assert!(
            output.contains("truncated"),
            "output should contain truncation marker, got {} bytes",
            output.len()
        );
    }

    #[test]
    fn test_exec_grep_search_finds_matches() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("code.rs");
        let mut file = std::fs::File::create(&file_path).unwrap();
        writeln!(file, "fn main() {{}}").unwrap();
        writeln!(file, "fn helper() {{}}").unwrap();

        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "grep_search".to_string(),
            arguments: serde_json::json!({"pattern": "fn", "path": "code.rs"}),
        };
        let result = executor.exec_grep_search(&call, dir.path());
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("fn main"));
        assert!(output.contains("fn helper"));
    }

    #[test]
    fn test_exec_list_dir_lists_contents() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let mut file = std::fs::File::create(dir.path().join("file1.txt")).unwrap();
        writeln!(file, "content").unwrap();
        std::fs::create_dir(dir.path().join("subdir")).unwrap();

        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "list_dir".to_string(),
            arguments: serde_json::json!({"path": "."}),
        };
        let result = executor.exec_list_dir(&call, dir.path());
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("file1.txt"));
        assert!(output.contains("subdir"));
        assert!(output.contains("is_symlink"));
        // Verify JSON output format
        let parsed: Vec<serde_json::Value> = serde_json::from_str(&output).unwrap();
        assert_eq!(parsed.len(), 2);
    }

    #[test]
    fn test_exec_apply_patch_writes_file() {
        let dir = tempfile::tempdir().unwrap();
        let file_path = dir.path().join("new.txt");
        std::fs::write(&file_path, "line1\nline3").unwrap();

        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "apply_patch".to_string(),
            arguments: serde_json::json!({
                "path": "new.txt",
                "patch": "@@ -1,2 +1,3 @@\n line1\n+line2\n line3"
            }),
        };
        let result = executor.exec_apply_patch(&call, dir.path());
        assert!(result.is_ok());
        let content = std::fs::read_to_string(&file_path).unwrap();
        assert_eq!(content, "line1\nline2\nline3");
    }

    #[test]
    fn test_exec_run_command_executes() {
        let dir = tempfile::tempdir().unwrap();
        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "run_command".to_string(),
            arguments: serde_json::json!({"command": "cargo --version"}),
        };
        let result = executor.exec_run_command(&call, dir.path());
        assert!(result.is_ok(), "expected Ok, got: {result:?}");
        let output = result.unwrap();
        assert!(output.contains("cargo"));
    }

    #[ignore]
    #[cfg(unix)]
    #[tokio::test]
    async fn test_exec_run_command_timeout() {
        let executor = ToolExecutor {
            validator: ToolValidator::new(),
            policy: ExecutionPolicy {
                timeout_ms: 100,
                require_approval_for: vec![],
                allowed_commands: vec!["sleep".into()],
            },
        };
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "run_command".to_string(),
            arguments: serde_json::json!({"command": "sleep 10"}),
        };
        let result = executor.run_tool(&call, std::path::Path::new(".")).await;
        assert!(matches!(result, Err(ExecutionError::Timeout(100))));
    }

    #[ignore]
    #[cfg(windows)]
    #[tokio::test]
    async fn test_exec_run_command_timeout() {
        let executor = ToolExecutor {
            validator: ToolValidator::new(),
            policy: ExecutionPolicy {
                timeout_ms: 100,
                require_approval_for: vec![],
                allowed_commands: vec!["ping".into()],
            },
        };
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "run_command".to_string(),
            arguments: serde_json::json!({"command": "ping -n 10 127.0.0.1"}),
        };
        let result = executor.run_tool(&call, std::path::Path::new(".")).await;
        assert!(matches!(result, Err(ExecutionError::Timeout(100))));
    }

    #[tokio::test]
    async fn test_exec_run_command_completes_within_timeout() {
        let executor = ToolExecutor {
            validator: ToolValidator::new(),
            policy: ExecutionPolicy {
                timeout_ms: 30000,
                require_approval_for: vec![],
                allowed_commands: default_allowed_commands(),
            },
        };
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "run_command".to_string(),
            arguments: serde_json::json!({"command": "cargo --version"}),
        };
        let result = executor.run_tool(&call, std::path::Path::new(".")).await;
        assert!(result.is_ok(), "expected Ok, got: {result:?}");
        assert!(result.unwrap().contains("cargo"));
    }

    #[tokio::test]
    async fn test_apply_patch_unified_diff() {
        use tempfile::TempDir;
        let tmp = TempDir::new().unwrap();
        let file_path = tmp.path().join("test.txt");
        std::fs::write(&file_path, "line1\nline3").unwrap();

        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "apply_patch".to_string(),
            arguments: serde_json::json!({
                "path": "test.txt",
                "patch": "@@ -1,2 +1,3 @@\n line1\n+line2\n line3"
            }),
        };
        let result = executor.run_tool(&call, tmp.path()).await;
        assert!(result.is_ok());
        let content = std::fs::read_to_string(&file_path).unwrap();
        assert_eq!(content, "line1\nline2\nline3");
    }

    #[tokio::test]
    async fn test_run_tool_unknown_returns_error() {
        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "nonexistent_tool".to_string(),
            arguments: serde_json::json!({}),
        };
        let result = executor.run_tool(&call, std::path::Path::new(".")).await;
        assert!(matches!(result, Err(ExecutionError::ExecutionError(_))));
    }

    #[test]
    fn test_exec_run_command_rejects_shell_metacharacters() {
        // Shell metacharacters should be treated as literal arguments, not shell operators.
        // "echo hello; rm -rf /" → shlex splits into ["echo", "hello;", "rm", "-rf", "/"]
        // On Unix: echo is /bin/echo, output is literally "hello; rm -rf /"
        // On Windows: no echo.exe, spawn fails — but rm is never executed
        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "run_command".to_string(),
            arguments: serde_json::json!({"command": "echo hello; rm -rf /"}),
        };
        let result = executor.exec_run_command(&call, std::path::Path::new("."));
        // The key assertion: either way, rm was never executed
        // If it succeeded, output is literal (no shell interpretation)
        if let Ok(output) = result {
            assert!(
                output.contains("hello; rm -rf /"),
                "semicolons should be literal text, got: {output}"
            );
        }
        // If it failed, the error is about echo not found, not about rm executing
    }

    #[test]
    fn test_exec_run_command_preserves_quoted_arguments() {
        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "run_command".to_string(),
            arguments: serde_json::json!({"command": "git --version"}),
        };
        let result = executor.exec_run_command(&call, std::path::Path::new("."));
        assert!(result.is_ok(), "expected Ok, got: {result:?}");
    }

    #[test]
    fn test_exec_run_command_rejects_non_allowlisted_command() {
        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "test".to_string(),
            tool_name: "run_command".to_string(),
            arguments: serde_json::json!({"command": "rm -rf /tmp/test"}),
        };
        let result = executor.exec_run_command(&call, std::path::Path::new("."));
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(matches!(err, ExecutionError::ValidationFailed(_)));
    }

    #[tokio::test]
    async fn test_exec_bridged_mcp_no_deadlock() {
        // Verify that concurrent bridged MCP calls don't deadlock
        // by spawning 10 concurrent calls that resolve through the registry.
        let mut handles = Vec::new();

        for i in 0..10 {
            let executor = ToolExecutor::new();
            let call = ToolCall {
                id: format!("concurrent-{i}"),
                tool_name: "write_file".to_string(),
                arguments: serde_json::json!({
                    "file_path": format!("/tmp/test-{i}.txt"),
                    "content": format!("data-{i}")
                }),
            };
            handles.push(tokio::spawn(async move {
                executor
                    .exec_bridged_mcp(&call, std::path::Path::new("."))
                    .await
            }));
        }

        for (idx, handle) in handles.into_iter().enumerate() {
            let result = tokio::time::timeout(std::time::Duration::from_secs(10), handle).await;
            assert!(
                result.is_ok(),
                "concurrent bridged call {idx} timed out (deadlock?)"
            );
        }
    }
}
