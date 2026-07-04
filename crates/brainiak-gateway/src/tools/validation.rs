//! Tool call validation — enforces safety rules before execution.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use thiserror::Error;

use super::registry::ToolRegistry;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors returned by the validator.
#[derive(Debug, Error)]
pub enum ValidationError {
    #[error("tool '{0}' not found in registry")]
    ToolNotFound(String),
    #[error("arguments do not match schema: {0}")]
    SchemaMismatch(String),
    #[error("path '{0}' escapes workspace boundary")]
    WorkspaceEscape(PathBuf),
    #[error("path '{0}' contains unsafe traversal ('..')")]
    PathTraversal(PathBuf),
    #[error("access to '{0}' is blocked by secret policy")]
    SecretPolicyViolation(PathBuf),
    #[error("destructive action '{0}' requires approval")]
    DestructiveAction(String),
    #[error("tool '{0}' requires approval")]
    ApprovalRequired(String),
}

// ---------------------------------------------------------------------------
// ToolCall
// ---------------------------------------------------------------------------

/// A validated tool call ready for execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    /// Unique call identifier.
    pub id: String,
    /// Name of the tool to execute.
    pub tool_name: String,
    /// JSON arguments for the tool.
    pub arguments: Value,
}

// ---------------------------------------------------------------------------
// ValidationRule
// ---------------------------------------------------------------------------

/// The validation rule that was checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationRule {
    ToolExists,
    ArgsMatchSchema,
    WorkspaceBoundary,
    PathSafety,
    SecretPolicy,
    DestructiveAction,
    ApprovalRequired,
}

// ---------------------------------------------------------------------------
// Severity
// ---------------------------------------------------------------------------

/// Severity level of a validation violation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

// ---------------------------------------------------------------------------
// ValidationViolation
// ---------------------------------------------------------------------------

/// A single validation violation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationViolation {
    /// The rule that was violated.
    pub rule: ValidationRule,
    /// Human-readable description of the violation.
    pub message: String,
    /// Severity of the violation.
    pub severity: Severity,
}

// ---------------------------------------------------------------------------
// ValidationResult
// ---------------------------------------------------------------------------

/// Result of validating a tool call.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ValidationResult {
    /// Whether the call is valid (no error-level violations).
    pub valid: bool,
    /// All violations found (errors and warnings).
    pub violations: Vec<ValidationViolation>,
    /// Whether explicit user approval is required before execution.
    pub requires_approval: bool,
}

impl ValidationResult {
    /// Creates a new valid result with no violations.
    pub fn valid() -> Self {
        Self {
            valid: true,
            violations: Vec::new(),
            requires_approval: false,
        }
    }

    /// Adds a violation to the result.
    ///
    /// Error-level violations mark the call invalid; warnings keep it valid
    /// but may still require explicit approval before execution.
    pub fn add_violation(
        &mut self,
        rule: ValidationRule,
        message: impl Into<String>,
        severity: Severity,
    ) {
        if severity == Severity::Error {
            self.valid = false;
        }
        self.violations.push(ValidationViolation {
            rule,
            message: message.into(),
            severity,
        });
    }

    /// Marks that approval is required.
    pub fn set_approval_required(&mut self) {
        self.requires_approval = true;
    }
}

// ---------------------------------------------------------------------------
// ToolValidator
// ---------------------------------------------------------------------------

/// Validates tool calls against workspace boundaries, schemas, and policies.
#[derive(Clone)]
pub struct ToolValidator;

impl ToolValidator {
    /// Creates a new validator (stateless, cheap to clone).
    pub fn new() -> Self {
        Self
    }

    /// Validates a tool call against the workspace root and registry.
    ///
    /// Runs 7 checks:
    /// 1. Tool exists in registry
    /// 2. Arguments match the tool's schema
    /// 3. File paths stay within workspace boundary
    /// 4. No path traversal (`..`) in paths
    /// 5. Secret policy (block .env, .ssh, private keys)
    /// 6. Destructive action check
    /// 7. Approval required check
    pub fn validate(
        &self,
        call: &ToolCall,
        workspace_root: &Path,
        registry: &ToolRegistry,
    ) -> ValidationResult {
        let mut result = ValidationResult::valid();

        self.check_tool_exists(call, registry, &mut result);
        self.check_args_match_schema(call, registry, &mut result);
        self.check_workspace_boundary(call, workspace_root, &mut result);
        self.check_path_safety(call, &mut result);
        self.check_secret_policy(call, &mut result);
        self.check_destructive_action(call, registry, &mut result);
        self.check_approval_required(call, registry, &mut result);

        result
    }

    /// Check 1: Tool exists in registry.
    fn check_tool_exists(
        &self,
        call: &ToolCall,
        registry: &ToolRegistry,
        result: &mut ValidationResult,
    ) {
        if registry.get(&call.tool_name).is_err() {
            result.add_violation(
                ValidationRule::ToolExists,
                format!("tool '{}' not found in registry", call.tool_name),
                Severity::Error,
            );
        }
    }

    /// Check 2: Arguments match the tool's schema (full JSON Schema validation).
    ///
    /// Uses the `jsonschema` crate to validate the arguments against the
    /// tool's JSON Schema. This checks types, patterns, enums, min/max,
    /// nested objects, and all other JSON Schema constraints.
    fn check_args_match_schema(
        &self,
        call: &ToolCall,
        registry: &ToolRegistry,
        result: &mut ValidationResult,
    ) {
        let Ok(tool) = registry.get(&call.tool_name) else {
            return; // Tool not found is handled by check_tool_exists
        };

        let schema = &tool.parameters_schema;

        // Compile the schema — if compilation fails, that's a config error
        let compiled = match jsonschema::validator_for(schema) {
            Ok(v) => v,
            Err(e) => {
                result.add_violation(
                    ValidationRule::ArgsMatchSchema,
                    format!("invalid tool schema: {}", e),
                    Severity::Error,
                );
                return;
            }
        };

        // Validate the arguments against the compiled schema
        let errors = compiled.iter_errors(&call.arguments);
        for error in errors {
            result.add_violation(
                ValidationRule::ArgsMatchSchema,
                format!("{}: {}", error.instance_path, error),
                Severity::Error,
            );
        }
    }

    /// Check 3: File paths stay within workspace boundary.
    fn check_workspace_boundary(
        &self,
        call: &ToolCall,
        workspace_root: &Path,
        result: &mut ValidationResult,
    ) {
        if let Value::Object(args) = &call.arguments {
            for key in ["path", "file_path", "target_path", "directory"] {
                if let Some(Value::String(path_str)) = args.get(key)
                    && let Err(msg) = validate_path_safety(path_str)
                {
                    result.add_violation(ValidationRule::WorkspaceBoundary, msg, Severity::Error);
                    continue;
                }

                if let Some(Value::String(path_str)) = args.get(key) {
                    let resolved = workspace_root.join(path_str);
                    // Try canonicalize first (for existing paths), fall back to string check
                    let escapes = if let Ok(canonical) = resolved.canonicalize() {
                        !is_path_within(&canonical, workspace_root)
                    } else {
                        // For non-existing paths, check if any component is ".."
                        resolved
                            .components()
                            .any(|c| matches!(c, std::path::Component::ParentDir))
                    };
                    if escapes {
                        result.add_violation(
                            ValidationRule::WorkspaceBoundary,
                            format!("path '{}' escapes workspace boundary", path_str),
                            Severity::Error,
                        );
                    }
                }
            }
        }
    }

    /// Check 4: No path traversal (`..`) in paths.
    fn check_path_safety(&self, call: &ToolCall, result: &mut ValidationResult) {
        if let Value::Object(args) = &call.arguments {
            for key in ["path", "file_path", "target_path", "directory"] {
                if let Some(Value::String(path_str)) = args.get(key)
                    && let Err(msg) = validate_path_safety(path_str)
                {
                    result.add_violation(ValidationRule::PathSafety, msg, Severity::Error);
                }
            }
        }
    }

    /// Check 5: Secret policy — block access to credentials, environment files,
    /// private keys, cloud configs, and database configs.
    fn check_secret_policy(&self, call: &ToolCall, result: &mut ValidationResult) {
        if let Value::Object(args) = &call.arguments {
            for key in ["path", "file_path", "target_path", "directory"] {
                if let Some(Value::String(path_str)) = args.get(key) {
                    let lower = path_str.to_lowercase();
                    let blocked_patterns = [
                        // Environment files
                        ".env",
                        ".env.local",
                        ".env.production",
                        ".env.development",
                        ".env.staging",
                        // Credential files
                        "credentials",
                        "token",
                        "secret",
                        "password",
                        "api-key",
                        "apikey",
                        // SSH keys
                        ".ssh",
                        "id_rsa",
                        "id_dsa",
                        "id_ecdsa",
                        "id_ed25519",
                        "private_key",
                        // Certificate files
                        ".pem",
                        ".p12",
                        // Git / network config
                        ".gitconfig",
                        ".netrc",
                        // Package manager config
                        ".npmrc",
                        ".pypirc",
                        // Docker config
                        ".docker/config.json",
                        // Cloud provider config
                        ".aws/credentials",
                        ".azure",
                        ".gcloud",
                        // GPG keys
                        ".gnupg",
                        "authorized_keys",
                        "known_hosts",
                        // Database configs
                        ".pgpass",
                        "my.cnf",
                        "redis.conf",
                    ];
                    for pattern in &blocked_patterns {
                        if lower.contains(pattern) {
                            result.add_violation(
                                ValidationRule::SecretPolicy,
                                format!("access to '{}' is blocked by secret policy", path_str),
                                Severity::Error,
                            );
                            break;
                        }
                    }
                }
            }
        }
    }

    /// Check 6: Destructive action check.
    fn check_destructive_action(
        &self,
        call: &ToolCall,
        registry: &ToolRegistry,
        result: &mut ValidationResult,
    ) {
        if let Ok(tool) = registry.get(&call.tool_name)
            && tool.destructive
        {
            result.add_violation(
                ValidationRule::DestructiveAction,
                format!("destructive action '{}' requires approval", call.tool_name),
                Severity::Warning,
            );
            result.set_approval_required();
        }
    }

    /// Check 7: Approval required check.
    fn check_approval_required(
        &self,
        call: &ToolCall,
        registry: &ToolRegistry,
        result: &mut ValidationResult,
    ) {
        if let Ok(tool) = registry.get(&call.tool_name)
            && tool.requires_approval
        {
            result.add_violation(
                ValidationRule::ApprovalRequired,
                format!("tool '{}' requires approval", call.tool_name),
                Severity::Warning,
            );
            result.set_approval_required();
        }
    }
}

// ---------------------------------------------------------------------------
// Shared path safety helpers
// ---------------------------------------------------------------------------

/// Validates a path string against unsafe patterns: UNC paths, device paths,
/// path traversal, and NTFS alternate data streams.
///
/// Returns `Ok(())` if the path is safe, or an error message describing the
/// violation. This is used by both `check_workspace_boundary` and
/// `check_path_safety` in the validator, and mirrors the checks in
/// `executor.rs::resolve_workspace_path`.
fn validate_path_safety(path_str: &str) -> Result<(), String> {
    // 1. Reject UNC paths (\\server\share or //server/share)
    if path_str.starts_with("\\\\") || path_str.starts_with("//") {
        return Err(format!("UNC paths are not allowed: '{path_str}'"));
    }

    // 2. Reject Windows device paths (\\.\ or \\?\)
    if path_str.starts_with("\\\\.\\") || path_str.starts_with("\\\\?\\") {
        return Err(format!("device paths are not allowed: '{path_str}'"));
    }

    // 3. Reject path traversal
    if path_str.contains("..") {
        return Err(format!(
            "path traversal ('..') is not allowed: '{path_str}'"
        ));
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
            return Err(format!(
                "NTFS alternate data streams are not allowed: '{path_str}'"
            ));
        }
    }
    #[cfg(not(windows))]
    {
        if path_str.contains(':') {
            return Err(format!("colon in path is not allowed: '{path_str}'"));
        }
    }

    Ok(())
}

/// Checks whether `resolved` is within `root`, using case-insensitive
/// comparison on Windows.
fn is_path_within(resolved: &Path, root: &Path) -> bool {
    #[cfg(windows)]
    {
        let root_str = root.to_string_lossy().to_lowercase();
        let resolved_str = resolved.to_string_lossy().to_lowercase();
        resolved_str.starts_with(&root_str)
    }
    #[cfg(not(windows))]
    {
        resolved.starts_with(root)
    }
}

impl Default for ToolValidator {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::registry::{ToolCategory, ToolDefinition, ToolRegistry};
    use serde_json::json;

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
            "delete_file",
            ToolCategory::FileSystem,
            Some(vec!["path"]),
            true,
            true,
        ));
        reg.register(make_tool(
            "run_command",
            ToolCategory::Command,
            Some(vec!["command"]),
            false,
            false,
        ));
        reg.register(make_tool(
            "git_push",
            ToolCategory::Git,
            Some(vec!["branch"]),
            true,
            true,
        ));
        reg
    }

    fn make_workspace() -> PathBuf {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/workspace"))
    }

    #[test]
    fn test_validate_tool_exists() {
        let registry = make_registry();
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "nonexistent".to_string(),
            arguments: json!({}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::ToolExists)
        );
    }

    #[test]
    fn test_validate_args_match_schema() {
        let registry = make_registry();
        let call = ToolCall {
            id: "2".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({}), // missing required "path"
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::ArgsMatchSchema)
        );
    }

    #[test]
    fn test_validate_args_match_schema_valid() {
        let registry = make_registry();
        let call = ToolCall {
            id: "3".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": "src/main.rs"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(result.valid);
    }

    #[test]
    fn test_validate_path_traversal() {
        let registry = make_registry();
        let call = ToolCall {
            id: "4".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": "../../etc/passwd"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::PathSafety)
        );
    }

    #[test]
    fn test_validate_secret_policy_env() {
        let registry = make_registry();
        let call = ToolCall {
            id: "5".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": ".env"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_ssh() {
        let registry = make_registry();
        let call = ToolCall {
            id: "6".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": ".ssh/id_rsa"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_env_local() {
        let registry = make_registry();
        let call = ToolCall {
            id: "env-local".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": ".env.local"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_gitconfig() {
        let registry = make_registry();
        let call = ToolCall {
            id: "gitconfig".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": ".gitconfig"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_netrc() {
        let registry = make_registry();
        let call = ToolCall {
            id: "netrc".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": ".netrc"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_npmrc() {
        let registry = make_registry();
        let call = ToolCall {
            id: "npmrc".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": ".npmrc"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_aws_credentials() {
        let registry = make_registry();
        let call = ToolCall {
            id: "aws-creds".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": ".aws/credentials"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_authorized_keys() {
        let registry = make_registry();
        let call = ToolCall {
            id: "auth-keys".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": "authorized_keys"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_pgpass() {
        let registry = make_registry();
        let call = ToolCall {
            id: "pgpass".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": ".pgpass"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_my_cnf() {
        let registry = make_registry();
        let call = ToolCall {
            id: "mycnf".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": "my.cnf"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_redis_conf() {
        let registry = make_registry();
        let call = ToolCall {
            id: "redis-conf".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": "redis.conf"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy)
        );
    }

    #[test]
    fn test_validate_secret_policy_safe_path_not_blocked() {
        let registry = make_registry();
        let call = ToolCall {
            id: "safe".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": "src/main.rs"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(
            !result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::SecretPolicy),
            "src/main.rs should NOT be blocked by secret policy"
        );
    }

    #[test]
    fn test_validate_destructive_action() {
        let registry = make_registry();
        let call = ToolCall {
            id: "7".to_string(),
            tool_name: "delete_file".to_string(),
            arguments: json!({"path": "src/main.rs"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(result.valid);
        assert!(result.requires_approval);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::DestructiveAction)
        );
    }

    #[test]
    fn test_validate_approval_required() {
        let registry = make_registry();
        let call = ToolCall {
            id: "8".to_string(),
            tool_name: "git_push".to_string(),
            arguments: json!({"branch": "main"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(result.valid);
        assert!(result.requires_approval);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::ApprovalRequired)
        );
    }

    #[test]
    fn test_validate_all_pass() {
        let registry = make_registry();
        let call = ToolCall {
            id: "9".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": "src/main.rs"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(result.valid);
        assert!(result.violations.is_empty());
        assert!(!result.requires_approval);
    }

    #[test]
    fn test_validation_result_valid() {
        let result = ValidationResult::valid();
        assert!(result.valid);
        assert!(result.violations.is_empty());
        assert!(!result.requires_approval);
    }

    #[test]
    fn test_validation_result_add_violation() {
        let mut result = ValidationResult::valid();
        result.add_violation(ValidationRule::PathSafety, "bad path", Severity::Error);
        assert!(!result.valid);
        assert_eq!(result.violations.len(), 1);
        assert_eq!(result.violations[0].severity, Severity::Error);
    }

    #[test]
    fn test_validation_result_set_approval() {
        let mut result = ValidationResult::valid();
        result.set_approval_required();
        assert!(result.requires_approval);
    }

    #[test]
    fn test_severity_serialization() {
        assert_eq!(
            serde_json::to_string(&Severity::Error).unwrap(),
            "\"error\""
        );
        assert_eq!(
            serde_json::to_string(&Severity::Warning).unwrap(),
            "\"warning\""
        );
    }

    #[test]
    fn test_validation_rule_serialization() {
        assert_eq!(
            serde_json::to_string(&ValidationRule::ToolExists).unwrap(),
            "\"tool_exists\""
        );
        assert_eq!(
            serde_json::to_string(&ValidationRule::ArgsMatchSchema).unwrap(),
            "\"args_match_schema\""
        );
    }

    #[test]
    fn test_tool_call_serialization() {
        let call = ToolCall {
            id: "test-1".to_string(),
            tool_name: "read_file".to_string(),
            arguments: json!({"path": "test.rs"}),
        };
        let serialized = serde_json::to_string(&call).unwrap();
        assert!(serialized.contains("test-1"));
        assert!(serialized.contains("read_file"));
    }

    #[test]
    fn test_validate_args_full_schema_type_mismatch() {
        let mut registry = ToolRegistry::new();
        registry.register(ToolDefinition {
            name: "test_type".to_string(),
            description: "Test".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "count": {"type": "integer"}
                },
                "required": ["count"]
            }),
            category: ToolCategory::FileSystem,
            requires_approval: false,
            destructive: false,
        });
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "test_type".to_string(),
            arguments: json!({"count": "not_an_integer"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::ArgsMatchSchema),
            "should detect type mismatch"
        );
    }

    #[test]
    fn test_validate_args_full_schema_pattern() {
        let mut registry = ToolRegistry::new();
        registry.register(ToolDefinition {
            name: "test_pattern".to_string(),
            description: "Test".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "email": {"type": "string", "pattern": "^[^@]+@[^@]+$"}
                },
                "required": ["email"]
            }),
            category: ToolCategory::FileSystem,
            requires_approval: false,
            destructive: false,
        });
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "test_pattern".to_string(),
            arguments: json!({"email": "not-an-email"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::ArgsMatchSchema),
            "should detect pattern mismatch"
        );
    }

    #[test]
    fn test_validate_args_full_schema_enum() {
        let mut registry = ToolRegistry::new();
        registry.register(ToolDefinition {
            name: "test_enum".to_string(),
            description: "Test".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "mode": {"type": "string", "enum": ["read", "write"]}
                },
                "required": ["mode"]
            }),
            category: ToolCategory::FileSystem,
            requires_approval: false,
            destructive: false,
        });
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "test_enum".to_string(),
            arguments: json!({"mode": "execute"}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::ArgsMatchSchema),
            "should detect enum violation"
        );
    }

    #[test]
    fn test_validate_args_full_schema_valid() {
        let mut registry = ToolRegistry::new();
        registry.register(ToolDefinition {
            name: "test_valid".to_string(),
            description: "Test".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "count": {"type": "integer", "minimum": 0}
                },
                "required": ["path"]
            }),
            category: ToolCategory::FileSystem,
            requires_approval: false,
            destructive: false,
        });
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "test_valid".to_string(),
            arguments: json!({"path": "src/main.rs", "count": 5}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(result.valid, "should be valid");
        assert!(
            !result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::ArgsMatchSchema),
            "should have no schema violations"
        );
    }

    #[test]
    fn test_validate_args_full_schema_nested_object() {
        let mut registry = ToolRegistry::new();
        registry.register(ToolDefinition {
            name: "test_nested".to_string(),
            description: "Test".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "config": {
                        "type": "object",
                        "properties": {
                            "timeout": {"type": "integer", "minimum": 0}
                        },
                        "required": ["timeout"]
                    }
                },
                "required": ["config"]
            }),
            category: ToolCategory::FileSystem,
            requires_approval: false,
            destructive: false,
        });
        let call = ToolCall {
            id: "1".to_string(),
            tool_name: "test_nested".to_string(),
            arguments: json!({"config": {"timeout": -1}}),
        };
        let result = ToolValidator::new().validate(&call, &make_workspace(), &registry);
        assert!(!result.valid);
        assert!(
            result
                .violations
                .iter()
                .any(|v| v.rule == ValidationRule::ArgsMatchSchema),
            "should detect nested object violation"
        );
    }
}
