//! SCHEMA-6601: Tool input schema validation.
//!
//! Provides a lightweight JSON Schema subset validator for MCP tool inputs.
//! Supports `type`, `required`, `properties`, `enum`, and `items` keywords.
//! No external `jsonschema` dependency — validation is implemented manually.

use std::collections::HashMap;
use std::sync::Mutex;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Result of validating a JSON value against a schema.
#[derive(Debug, Clone, PartialEq)]
pub enum ValidationResult {
    /// The input satisfies the schema.
    Valid,
    /// The input violates one or more schema constraints.
    Invalid { errors: Vec<ValidationError> },
}

/// A single validation failure.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationError {
    /// JSON Pointer-style path to the offending value (e.g. `"/args/name"`).
    pub path: String,
    /// Human-readable description of the failure.
    pub message: String,
    /// What the schema expected.
    pub expected: String,
    /// What the input actually contained.
    pub actual: String,
}

impl ValidationResult {
    /// Returns `true` when the result is `Valid`.
    pub fn is_valid(&self) -> bool {
        matches!(self, ValidationResult::Valid)
    }

    /// Collects all error messages, or an empty vec when valid.
    pub fn errors(&self) -> &[ValidationError] {
        match self {
            ValidationResult::Valid => &[],
            ValidationResult::Invalid { errors } => errors,
        }
    }
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: {} (expected: {}, actual: {})",
            self.path, self.message, self.expected, self.actual
        )
    }
}

// ---------------------------------------------------------------------------
// SchemaValidator
// ---------------------------------------------------------------------------

/// Stores and validates JSON Schemas for MCP tools.
///
/// Schemas are registered by tool name and looked up at dispatch time.
/// Thread-safe via internal `Mutex` on the schema map.
pub struct SchemaValidator {
    schemas: Mutex<HashMap<String, serde_json::Value>>,
}

impl Default for SchemaValidator {
    fn default() -> Self {
        Self::new()
    }
}

impl SchemaValidator {
    /// Create an empty validator with no schemas registered.
    pub fn new() -> Self {
        Self {
            schemas: Mutex::new(HashMap::new()),
        }
    }

    /// Register (or replace) the JSON Schema for a tool.
    pub fn register_schema(&self, tool_name: &str, schema: serde_json::Value) {
        let mut map = self.schemas.lock().expect("schemas mutex poisoned");
        map.insert(tool_name.to_string(), schema);
    }

    /// Returns `true` when a schema has been registered for the tool.
    pub fn has_schema(&self, tool_name: &str) -> bool {
        let map = self.schemas.lock().expect("schemas mutex poisoned");
        map.contains_key(tool_name)
    }

    /// Validate `input` against the schema registered for `tool_name`.
    ///
    /// If no schema is registered the result is `Valid` (validation is
    /// skipped), allowing tools without schemas to pass through.
    pub fn validate(&self, tool_name: &str, input: &serde_json::Value) -> ValidationResult {
        let schema = {
            let map = self.schemas.lock().expect("schemas mutex poisoned");
            match map.get(tool_name) {
                Some(s) => s.clone(),
                None => return ValidationResult::Valid,
            }
        };

        let mut errors = Vec::new();
        validate_value(input, &schema, "", &mut errors);

        if errors.is_empty() {
            ValidationResult::Valid
        } else {
            ValidationResult::Invalid { errors }
        }
    }
}

// ---------------------------------------------------------------------------
// Core validation logic
// ---------------------------------------------------------------------------

/// Recursively validate `value` against `schema`, appending errors to `errors`.
///
/// `path` is a JSON Pointer-style string (e.g. `""`, `"/name"`, `"/items/0"`).
fn validate_value(
    value: &serde_json::Value,
    schema: &serde_json::Value,
    path: &str,
    errors: &mut Vec<ValidationError>,
) {
    let schema_obj = match schema.as_object() {
        Some(obj) => obj,
        None => return, // non-object schemas are treated as permissive
    };

    // ── type ────────────────────────────────────────────────────────────
    if let Some(type_val) = schema_obj.get("type")
        && let Some(type_str) = type_val.as_str()
        && !check_type(value, type_str)
    {
        errors.push(ValidationError {
            path: path_display(path),
            message: format!("expected type `{type_str}`"),
            expected: type_str.to_string(),
            actual: type_name(value),
        });
        // Type mismatch is fatal for this node — no point checking
        // further keywords that assume a specific type.
        return;
    }

    // ── enum ───────────────────────────────────────────────────────────
    if let Some(enum_arr) = schema_obj.get("enum").and_then(|v| v.as_array())
        && !enum_arr.iter().any(|allowed| allowed == value)
    {
        errors.push(ValidationError {
            path: path_display(path),
            message: "value is not one of the allowed enum values".to_string(),
            expected: format!("{enum_arr:?}"),
            actual: value.to_string(),
        });
    }

    // ── required + properties (object) ──────────────────────────────────
    if value.is_object() {
        if let Some(required) = schema_obj.get("required").and_then(|v| v.as_array()) {
            let obj = value.as_object().expect("checked is_object above");
            for req in required {
                if let Some(key) = req.as_str()
                    && !obj.contains_key(key)
                {
                    errors.push(ValidationError {
                        path: format!("{}/{}", path_display(path), key),
                        message: "missing required property".to_string(),
                        expected: key.to_string(),
                        actual: "<missing>".to_string(),
                    });
                }
            }
        }

        if let Some(properties) = schema_obj.get("properties").and_then(|v| v.as_object()) {
            let obj = value.as_object().expect("checked is_object above");
            for (key, prop_schema) in properties {
                if let Some(child) = obj.get(key) {
                    let child_path = format!("{}/{}", path_display(path), key);
                    validate_value(child, prop_schema, &child_path, errors);
                }
                // Missing optional properties are fine — only `required`
                // flags them.
            }
        }
    }

    // ── items (array) ───────────────────────────────────────────────────
    if value.is_array()
        && let Some(items_schema) = schema_obj.get("items")
    {
        let arr = value.as_array().expect("checked is_array above");
        for (i, item) in arr.iter().enumerate() {
            let item_path = format!("{}/{}", path_display(path), i);
            validate_value(item, items_schema, &item_path, errors);
        }
    }
}

/// Check whether `value` matches the JSON Schema `type` string.
fn check_type(value: &serde_json::Value, type_str: &str) -> bool {
    match type_str {
        "string" => value.is_string(),
        "number" => value.is_number(),
        "integer" => {
            value.is_i64() || value.is_u64() || value.as_f64().is_some_and(|f| f.fract() == 0.0)
        }
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "null" => value.is_null(),
        _ => true, // unknown types are permissive
    }
}

/// Human-readable type name for a JSON value.
fn type_name(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "null".into(),
        serde_json::Value::Bool(_) => "boolean".into(),
        serde_json::Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                "integer".into()
            } else {
                "number".into()
            }
        }
        serde_json::Value::String(_) => "string".into(),
        serde_json::Value::Array(_) => "array".into(),
        serde_json::Value::Object(_) => "object".into(),
    }
}

/// Normalise a path for display — empty path becomes `"/"`.
fn path_display(path: &str) -> String {
    if path.is_empty() {
        "/".to_string()
    } else {
        path.to_string()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_validator() -> SchemaValidator {
        let sv = SchemaValidator::new();
        sv.register_schema(
            "search",
            json!({
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer" },
                    "filters": {
                        "type": "object",
                        "properties": {
                            "language": { "type": "string" },
                            "kind": { "type": "string", "enum": ["function", "class", "trait"] }
                        }
                    }
                }
            }),
        );
        sv
    }

    #[test]
    fn test_valid_input_passes() {
        let sv = make_validator();
        let input = json!({
            "query": "TokenBucket",
            "limit": 10,
            "filters": { "language": "rust", "kind": "function" }
        });
        let result = sv.validate("search", &input);
        assert_eq!(result, ValidationResult::Valid);
    }

    #[test]
    fn test_missing_required_field_fails() {
        let sv = make_validator();
        let input = json!({ "limit": 10 });
        let result = sv.validate("search", &input);
        assert!(matches!(result, ValidationResult::Invalid { .. }));
        let errors = result.errors();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].path.ends_with("/query"));
        assert_eq!(errors[0].actual, "<missing>");
    }

    #[test]
    fn test_wrong_type_fails() {
        let sv = make_validator();
        let input = json!({ "query": 123 });
        let result = sv.validate("search", &input);
        assert!(matches!(result, ValidationResult::Invalid { .. }));
        let errors = result.errors();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].expected == "string");
        assert_eq!(errors[0].actual, "integer");
    }

    #[test]
    fn test_invalid_enum_value_fails() {
        let sv = make_validator();
        let input = json!({
            "query": "test",
            "filters": { "kind": "module" }
        });
        let result = sv.validate("search", &input);
        assert!(matches!(result, ValidationResult::Invalid { .. }));
        let errors = result.errors();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].path.ends_with("/filters/kind"));
    }

    #[test]
    fn test_nested_property_validation() {
        let sv = SchemaValidator::new();
        sv.register_schema(
            "nested",
            json!({
                "type": "object",
                "required": ["config"],
                "properties": {
                    "config": {
                        "type": "object",
                        "required": ["name"],
                        "properties": {
                            "name": { "type": "string" },
                            "enabled": { "type": "boolean" }
                        }
                    }
                }
            }),
        );

        // Missing nested required field
        let input = json!({ "config": { "enabled": true } });
        let result = sv.validate("nested", &input);
        assert!(matches!(result, ValidationResult::Invalid { .. }));
        let errors = result.errors();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].path.ends_with("/config/name"));

        // Wrong nested type
        let input2 = json!({ "config": { "name": 42, "enabled": "yes" } });
        let result2 = sv.validate("nested", &input2);
        assert!(matches!(result2, ValidationResult::Invalid { .. }));
        let errors2 = result2.errors();
        assert_eq!(errors2.len(), 2);
        assert!(errors2.iter().any(|e| e.path.ends_with("/config/name")));
        assert!(errors2.iter().any(|e| e.path.ends_with("/config/enabled")));
    }

    #[test]
    fn test_no_schema_returns_valid() {
        let sv = SchemaValidator::new();
        let input = json!({ "anything": true });
        let result = sv.validate("unregistered_tool", &input);
        assert_eq!(result, ValidationResult::Valid);
    }

    #[test]
    fn test_has_schema() {
        let sv = make_validator();
        assert!(sv.has_schema("search"));
        assert!(!sv.has_schema("nonexistent"));
    }

    #[test]
    fn test_array_items_validation() {
        let sv = SchemaValidator::new();
        sv.register_schema(
            "batch",
            json!({
                "type": "object",
                "required": ["ids"],
                "properties": {
                    "ids": {
                        "type": "array",
                        "items": { "type": "string" }
                    }
                }
            }),
        );

        // Valid array of strings
        let input = json!({ "ids": ["a", "b", "c"] });
        assert_eq!(sv.validate("batch", &input), ValidationResult::Valid);

        // Array with wrong item type
        let input2 = json!({ "ids": ["a", 42, "c"] });
        let result = sv.validate("batch", &input2);
        assert!(matches!(result, ValidationResult::Invalid { .. }));
        let errors = result.errors();
        assert_eq!(errors.len(), 1);
        assert!(errors[0].path.ends_with("/ids/1"));
    }
}
