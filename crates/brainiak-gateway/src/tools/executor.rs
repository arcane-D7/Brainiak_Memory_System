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
        let exec_result = self.run_tool(call);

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

    /// Runs the actual tool execution (stub implementations).
    fn run_tool(&self, call: &ToolCall) -> Result<String, ExecutionError> {
        match call.tool_name.as_str() {
            "read_file" => self.exec_read_file(call),
            "grep_search" => self.exec_grep_search(call),
            "list_dir" => self.exec_list_dir(call),
            "apply_patch" => self.exec_apply_patch(call),
            "run_command" => self.exec_run_command(call),
            "get_logs" => Ok("[2026-06-19T10:00:00Z] INFO: Application started\n[2026-06-19T10:00:01Z] INFO: Ready".to_string()),
            "browser_open" => Ok("Browser opened at about:blank".to_string()),
            "browser_click" => Ok("Clicked element #submit".to_string()),
            "browser_screenshot" => Ok("Screenshot captured (base64 placeholder)".to_string()),
            "deploy" => Ok("Deploy executed (stub)".to_string()),
            _ => Ok(format!("Tool '{}' executed (stub)", call.tool_name)),
        }
    }

    /// Stub: read_file — reads actual disk content.
    fn exec_read_file(&self, call: &ToolCall) -> Result<String, ExecutionError> {
        if let serde_json::Value::Object(args) = &call.arguments {
            if let Some(serde_json::Value::String(path)) = args.get("path") {
                match std::fs::read_to_string(path) {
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
        } else {
            Err(ExecutionError::ExecutionError(
                "read_file: invalid arguments".to_string(),
            ))
        }
    }

    /// Stub: grep_search — simple text search in a file.
    fn exec_grep_search(&self, call: &ToolCall) -> Result<String, ExecutionError> {
        if let serde_json::Value::Object(args) = &call.arguments {
            if let (Some(pattern), Some(path)) = (
                args.get("pattern").and_then(|v| v.as_str()),
                args.get("path").and_then(|v| v.as_str()),
            ) {
                let content = std::fs::read_to_string(path).map_err(|e| {
                    ExecutionError::ExecutionError(format!("failed to read '{}': {}", path, e))
                })?;
                let matches: Vec<String> = content
                    .lines()
                    .enumerate()
                    .filter(|(_, line)| line.contains(pattern))
                    .map(|(num, line)| format!("{}: {}", num + 1, line))
                    .collect();
                Ok(matches.join("\n"))
            } else {
                Err(ExecutionError::ExecutionError(
                    "grep_search: missing 'pattern' or 'path' argument".to_string(),
                ))
            }
        } else {
            Err(ExecutionError::ExecutionError(
                "grep_search: invalid arguments".to_string(),
            ))
        }
    }

    /// Stub: list_dir — lists directory contents.
    fn exec_list_dir(&self, call: &ToolCall) -> Result<String, ExecutionError> {
        if let serde_json::Value::Object(args) = &call.arguments {
            if let Some(serde_json::Value::String(path)) = args.get("path") {
                let entries: Vec<String> = std::fs::read_dir(path)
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
        } else {
            Err(ExecutionError::ExecutionError(
                "list_dir: invalid arguments".to_string(),
            ))
        }
    }

    /// Stub: apply_patch — no-op (does not modify files).
    #[allow(dead_code)]
    fn exec_apply_patch(&self, _call: &ToolCall) -> Result<String, ExecutionError> {
        Ok("Patch applied (stub — no file modifications)".to_string())
    }

    /// Stub: run_command — mock execution.
    fn exec_run_command(&self, call: &ToolCall) -> Result<String, ExecutionError> {
        if let serde_json::Value::Object(args) = &call.arguments {
            if let Some(serde_json::Value::String(cmd)) = args.get("command") {
                Ok(format!("Mock execution: {}\nExit code: 0", cmd))
            } else {
                Err(ExecutionError::ExecutionError(
                    "run_command: missing 'command' argument".to_string(),
                ))
            }
        } else {
            Err(ExecutionError::ExecutionError(
                "run_command: invalid arguments".to_string(),
            ))
        }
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
}
