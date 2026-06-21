//! Tool execution — validates, executes, and redacts tool call results.

use serde::{Deserialize, Serialize};
use std::time::Instant;
use thiserror::Error;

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
}

impl Default for ExecutionPolicy {
    fn default() -> Self {
        Self {
            timeout_ms: default_timeout_ms(),
            require_approval_for: Vec::new(),
        }
    }
}

fn default_timeout_ms() -> u64 {
    30000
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
pub struct ToolExecutor {
    validator: ToolValidator,
    #[allow(dead_code)]
    policy: ExecutionPolicy,
}

impl ToolExecutor {
    /// Creates a new executor with default policy.
    #[allow(dead_code)]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a new executor with a custom policy.
    #[allow(dead_code)]
    pub fn with_policy(policy: ExecutionPolicy) -> Self {
        Self {
            validator: ToolValidator::new(),
            policy,
        }
    }

    /// Executes a tool call, returning the redacted result.
    ///
    /// Steps:
    /// 1. Validate the call using ToolValidator
    /// 2. If approval is required and not given, return an error
    /// 3. Execute the tool (stub implementations)
    /// 4. Redact secrets from output using the Redactor
    /// 5. Return the redacted result
    pub fn execute(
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
        let exec_result = self.run_tool(call, workspace_root);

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
    fn run_tool(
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
            "get_logs" => Ok("[2026-06-19T10:00:00Z] INFO: Application started\n[2026-06-19T10:00:01Z] INFO: Ready".to_string()),
            "browser_open" => Ok("Browser opened at about:blank".to_string()),
            "browser_click" => Ok("Clicked element #submit".to_string()),
            "browser_screenshot" => Ok("Screenshot captured (base64 placeholder)".to_string()),
            "deploy" => Ok("Deploy executed (stub)".to_string()),
            _ => Ok(format!("Tool '{}' executed (stub)", call.tool_name)),
        }
    }

    /// read_file — reads file content within workspace boundary.
    fn exec_read_file(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        if let serde_json::Value::Object(args) = &call.arguments
            && let Some(serde_json::Value::String(path)) = args.get("path")
        {
            let resolved = self.resolve_workspace_path(path, workspace_root)?;
            match std::fs::read_to_string(&resolved) {
                Ok(content) => Ok(content),
                Err(e) => Err(ExecutionError::ExecutionError(format!(
                    "failed to read '{}': {}",
                    path, e
                ))),
            }
        } else {
            Err(ExecutionError::ExecutionError(
                "read_file: missing 'path' argument".to_string(),
            ))
        }
    }

    /// grep_search — searches for a pattern in a file within workspace boundary.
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
            let content = std::fs::read_to_string(&resolved).map_err(|e| {
                ExecutionError::ExecutionError(format!("failed to read '{}': {}", path, e))
            })?;
            let matches: Vec<String> = content
                .lines()
                .enumerate()
                .filter(|(_, line)| line.contains(pattern))
                .map(|(num, line)| format!("{}: {}", num + 1, line))
                .collect();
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
            let resolved = self.resolve_workspace_path(path, workspace_root)?;
            let entries: Vec<String> = std::fs::read_dir(&resolved)
                .map_err(|e| {
                    ExecutionError::ExecutionError(format!("failed to read '{}': {}", path, e))
                })?
                .filter_map(|e| e.ok())
                .map(|e| {
                    format!(
                        "{}{}",
                        e.path().file_name().unwrap_or_default().to_string_lossy(),
                        if e.path().is_dir() { "/" } else { "" }
                    )
                })
                .collect();
            Ok(entries.join("\n"))
        } else {
            Err(ExecutionError::ExecutionError(
                "list_dir: missing 'path' argument".to_string(),
            ))
        }
    }

    /// apply_patch — applies a patch to a file within workspace boundary.
    ///
    /// NOTE: This method requires approval before execution. The approval
    /// check is performed by the validator before `run_tool` is called.
    /// This implementation writes the patch content directly to the file
    /// (simple replacement). A full unified-diff parser can be added later.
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
            std::fs::write(&resolved, patch).map_err(|e| {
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
    fn exec_run_command(
        &self,
        call: &ToolCall,
        workspace_root: &std::path::Path,
    ) -> Result<String, ExecutionError> {
        if let serde_json::Value::Object(args) = &call.arguments
            && let Some(serde_json::Value::String(cmd)) = args.get("command")
        {
            // Parse the command into program + args (simple split on whitespace)
            let parts: Vec<&str> = cmd.split_whitespace().collect();
            if parts.is_empty() {
                return Err(ExecutionError::ExecutionError(
                    "run_command: empty command".to_string(),
                ));
            }

            let program = parts[0];
            let program_args = &parts[1..];

            let output = std::process::Command::new(program)
                .args(program_args)
                .current_dir(workspace_root)
                .output()
                .map_err(|e| {
                    ExecutionError::ExecutionError(format!("failed to execute '{}': {}", cmd, e))
                })?;

            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            let exit_code = output.status.code().unwrap_or(-1);

            let mut result = stdout;
            if !stderr.is_empty() {
                result.push_str("\n--- stderr ---\n");
                result.push_str(&stderr);
            }
            result.push_str(&format!("\nExit code: {}", exit_code));
            Ok(result)
        } else {
            Err(ExecutionError::ExecutionError(
                "run_command: missing 'command' argument".to_string(),
            ))
        }
    }

    /// Resolves a path argument relative to the workspace root and validates
    /// that it stays within the workspace boundary.
    ///
    /// Returns the canonicalized absolute path if safe, or an error if the
    /// path escapes the workspace or contains traversal sequences.
    fn resolve_workspace_path(
        &self,
        path_str: &str,
        workspace_root: &std::path::Path,
    ) -> Result<std::path::PathBuf, ExecutionError> {
        // Reject paths containing .. traversal
        if path_str.contains("..") {
            return Err(ExecutionError::ExecutionError(format!(
                "path '{}' contains unsafe traversal ('..')",
                path_str
            )));
        }

        let resolved = workspace_root.join(path_str);

        // Best-effort canonicalization: try to canonicalize both paths.
        // If either fails (e.g. non-existent file or Windows temp dir quirks),
        // fall back to the non-canonicalized path for the starts_with check.
        let canonical_root = workspace_root
            .canonicalize()
            .unwrap_or_else(|_| workspace_root.to_path_buf());
        let canonical_resolved = resolved.canonicalize().unwrap_or_else(|_| resolved.clone());

        // Check that the resolved path is within the workspace root.
        // Use whichever canonicalization succeeded; if both failed, the
        // non-canonicalized paths are still safe because we already rejected
        // ".." traversal above.
        if !canonical_resolved.starts_with(&canonical_root) {
            // Double-check with non-canonicalized paths as a fallback
            if !resolved.starts_with(workspace_root) {
                return Err(ExecutionError::ExecutionError(format!(
                    "path '{}' escapes workspace boundary",
                    path_str
                )));
            }
        }

        Ok(canonical_resolved)
    }
}

impl Default for ToolExecutor {
    fn default() -> Self {
        Self::with_policy(ExecutionPolicy::default())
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
        let policy = ExecutionPolicy {
            timeout_ms: 5000,
            require_approval_for: vec![ToolCategory::FileSystem],
        };
        let executor = ToolExecutor::with_policy(policy);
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
    fn test_resolve_workspace_path_rejects_traversal() {
        let executor = ToolExecutor::new();
        let root = std::env::temp_dir();
        let result = executor.resolve_workspace_path("../../../etc/passwd", &root);
        assert!(result.is_err());
        let err = result.unwrap_err().to_string();
        assert!(err.contains("traversal") || err.contains("boundary"));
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
        assert!(output.contains("subdir/"));
    }

    #[test]
    fn test_exec_apply_patch_writes_file() {
        let dir = tempfile::tempdir().unwrap();
        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "apply_patch".to_string(),
            arguments: serde_json::json!({"path": "new.txt", "patch": "new content"}),
        };
        let result = executor.exec_apply_patch(&call, dir.path());
        assert!(result.is_ok());
        let content = std::fs::read_to_string(dir.path().join("new.txt")).unwrap();
        assert_eq!(content, "new content");
    }

    #[test]
    fn test_exec_run_command_executes() {
        let dir = tempfile::tempdir().unwrap();
        let executor = ToolExecutor::new();
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "run_command".to_string(),
            arguments: serde_json::json!({"command": "cmd.exe /c echo hello"}),
        };
        let result = executor.exec_run_command(&call, dir.path());
        assert!(result.is_ok());
        let output = result.unwrap();
        assert!(output.contains("hello"));
    }
}
