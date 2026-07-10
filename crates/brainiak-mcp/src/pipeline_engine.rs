//! Pipeline Composition Engine — named pipeline templates with parameter substitution.
//!
//! COMP-6502: Allows registering reusable pipeline templates that can be
//! instantiated with different parameter sets. Supports `${param.name}`
//! substitution in string values within pipeline step inputs.

use crate::pipeline::Pipeline;
use anyhow::Result;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;

// ---------------------------------------------------------------------------
// PipelineTemplate
// ---------------------------------------------------------------------------

/// A named, reusable pipeline template with default parameters.
///
/// Templates can be registered in a [`PipelineEngine`] and later retrieved
/// by name. When a template is instantiated, its `default_params` are merged
/// with caller-supplied parameters and `${param.*}` placeholders in step
/// inputs are substituted.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineTemplate {
    /// Human-readable template name (also used as the registry key).
    pub name: String,
    /// Description of what the pipeline does.
    pub description: String,
    /// The pipeline definition (steps, conditions, etc.).
    pub pipeline: Pipeline,
    /// Default parameter values that may be overridden at instantiation time.
    pub default_params: serde_json::Value,
}

// ---------------------------------------------------------------------------
// PipelineEngine
// ---------------------------------------------------------------------------

/// Manages a collection of named [`PipelineTemplate`]s.
///
/// The engine is thread-safe — all mutations go through an internal
/// `Mutex`. It supports serialization to / deserialization from JSON
/// so that template libraries can be persisted and shared.
pub struct PipelineEngine {
    templates: Mutex<HashMap<String, PipelineTemplate>>,
}

impl PipelineEngine {
    /// Create a new empty engine.
    pub fn new() -> Self {
        Self {
            templates: Mutex::new(HashMap::new()),
        }
    }

    /// Register a pipeline template under the given name.
    ///
    /// If a template with the same name already exists it is replaced.
    pub fn register(
        &self,
        name: impl Into<String>,
        description: impl Into<String>,
        pipeline: Pipeline,
        default_params: serde_json::Value,
    ) {
        let key = name.into();
        let template = PipelineTemplate {
            name: key.clone(),
            description: description.into(),
            pipeline,
            default_params,
        };
        let mut templates = self.templates.lock().expect("templates mutex poisoned");
        templates.insert(key, template);
    }

    /// Retrieve a registered template by name.
    pub fn get(&self, name: &str) -> Option<PipelineTemplate> {
        let templates = self.templates.lock().expect("templates mutex poisoned");
        templates.get(name).cloned()
    }

    /// Return the names of all registered templates, sorted alphabetically
    /// for deterministic output.
    pub fn list(&self) -> Vec<String> {
        let templates = self.templates.lock().expect("templates mutex poisoned");
        let mut names: Vec<String> = templates.keys().cloned().collect();
        names.sort();
        names
    }

    /// Serialize all registered templates to a JSON array.
    ///
    /// Each element is a full [`PipelineTemplate`] object.
    pub fn to_json(&self) -> serde_json::Value {
        let templates = self.templates.lock().expect("templates mutex poisoned");
        let mut entries: Vec<&PipelineTemplate> = templates.values().collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        serde_json::to_value(&entries).unwrap_or(Value::Null)
    }

    /// Deserialize templates from a JSON array and return a new engine
    /// populated with them.
    ///
    /// The input must be an array of objects that deserialize into
    /// [`PipelineTemplate`].
    pub fn from_json(json: &serde_json::Value) -> Result<Self> {
        let entries: Vec<PipelineTemplate> = serde_json::from_value(json.clone())?;
        let engine = Self::new();
        {
            let mut templates = engine.templates.lock().expect("templates mutex poisoned");
            for entry in entries {
                templates.insert(entry.name.clone(), entry);
            }
        }
        Ok(engine)
    }
}

impl Default for PipelineEngine {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Parameter substitution
// ---------------------------------------------------------------------------

/// Substitute `${param.name}` patterns in a JSON value using the provided
/// parameter map.
///
/// This recursively walks the JSON tree. For every string value it looks for
/// the pattern `${param.<path>}` and replaces it with the corresponding value
/// from `params`. If the parameter is missing the original placeholder text
/// is left untouched.
///
/// # Examples
///
/// ```
/// # use brainiak_mcp::pipeline_engine::substitute_params;
/// # use serde_json::json;
/// let value = json!({ "query": "${param.search_term}", "limit": 10 });
/// let params = json!({ "search_term": "hello world" });
/// let result = substitute_params(&value, &params);
/// assert_eq!(result["query"], "hello world");
/// ```
pub fn substitute_params(value: &Value, params: &Value) -> Value {
    match value {
        Value::String(s) => Value::String(substitute_string_params(s, params)),
        Value::Object(obj) => {
            let mut new_obj = serde_json::Map::new();
            for (k, v) in obj {
                new_obj.insert(k.clone(), substitute_params(v, params));
            }
            Value::Object(new_obj)
        }
        Value::Array(arr) => {
            Value::Array(arr.iter().map(|v| substitute_params(v, params)).collect())
        }
        _ => value.clone(),
    }
}

/// Replace all `${param.<path>}` occurrences in a single string.
///
/// If the *entire* string is a single placeholder (e.g. `"${param.limit}"`)
/// and the referenced parameter is a non-string JSON value (number, bool,
/// array, object), the raw JSON value is substituted so the result remains
/// type-correct. Otherwise the placeholder is replaced with the stringified
/// value and any surrounding text is preserved.
fn substitute_string_params(s: &str, params: &Value) -> String {
    // Fast path: no placeholders at all.
    if !s.contains("${param.") {
        return s.to_string();
    }

    // If the entire string is a single placeholder, we can substitute the
    // raw JSON value (preserving numbers, booleans, arrays, objects).
    let trimmed = s.trim();
    if let Some(inner) = parse_single_placeholder(trimmed) {
        if let Some(val) = resolve_param(&inner, params) {
            return match &val {
                Value::String(inner_str) => inner_str.clone(),
                _ => val.to_string(),
            };
        }
        return s.to_string();
    }

    // Otherwise, replace all occurrences inline.
    let mut result = s.to_string();
    while let Some(start) = result.find("${param.") {
        if let Some(end) = result[start..].find('}') {
            let placeholder = &result[start..start + end + 1];
            let inner = &placeholder[2..placeholder.len() - 1]; // strip ${ and }
            if let Some(val) = resolve_param(inner, params) {
                let replacement = match &val {
                    Value::String(inner_str) => inner_str.clone(),
                    _ => val.to_string(),
                };
                result = format!(
                    "{}{}{}",
                    &result[..start],
                    replacement,
                    &result[start + end + 1..]
                );
            } else {
                // Parameter not found — leave the placeholder as-is and
                // advance past it to avoid an infinite loop.
                break;
            }
        } else {
            // No closing brace — malformed, stop.
            break;
        }
    }
    result
}

/// If `s` is exactly `${param.<path>}` return the inner path, else `None`.
fn parse_single_placeholder(s: &str) -> Option<String> {
    if !s.starts_with("${param.") || !s.ends_with('}') {
        return None;
    }
    // Ensure there's only one placeholder (no extra text).
    let inner = &s[2..s.len() - 1];
    if inner.contains("${") {
        return None;
    }
    Some(inner.to_string())
}

/// Resolve a dotted parameter path like `param.search_term` against `params`.
///
/// The leading `param.` prefix is stripped, then the remaining segments are
/// navigated as nested object keys.
fn resolve_param(path: &str, params: &Value) -> Option<Value> {
    let path = path.strip_prefix("param.")?;
    if path.is_empty() {
        return Some(params.clone());
    }

    let mut current = params;
    for segment in path.split('.') {
        let segment = segment.trim();
        if segment.is_empty() {
            continue;
        }
        current = current.get(segment)?;
    }
    Some(current.clone())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::{Pipeline, PipelineStep};

    // Helper: build a simple pipeline with one step.
    fn sample_pipeline() -> Pipeline {
        Pipeline {
            steps: vec![PipelineStep {
                id: "step1".to_string(),
                tool: "search_workspace".to_string(),
                input: serde_json::json!({ "query": "${param.search_term}" }),
                ..Default::default()
            }],
        }
    }

    // ── Test 1: register and get ───────────────────────────────────────

    #[test]
    fn test_register_and_get() {
        let engine = PipelineEngine::new();
        engine.register(
            "search_pipeline",
            "Searches the workspace",
            sample_pipeline(),
            serde_json::json!({ "search_term": "default" }),
        );

        let template = engine
            .get("search_pipeline")
            .expect("template should exist");
        assert_eq!(template.name, "search_pipeline");
        assert_eq!(template.description, "Searches the workspace");
        assert_eq!(template.pipeline.steps.len(), 1);
        assert_eq!(template.default_params["search_term"], "default");
    }

    // ── Test 2: list returns all names ─────────────────────────────────

    #[test]
    fn test_list_returns_all_names() {
        let engine = PipelineEngine::new();
        engine.register("alpha", "First", sample_pipeline(), serde_json::json!({}));
        engine.register("beta", "Second", sample_pipeline(), serde_json::json!({}));
        engine.register("gamma", "Third", sample_pipeline(), serde_json::json!({}));

        let names = engine.list();
        assert_eq!(names.len(), 3);
        // Should be sorted alphabetically.
        assert_eq!(names, vec!["alpha", "beta", "gamma"]);
    }

    // ── Test 3: to_json / from_json roundtrip ───────────────────────────

    #[test]
    fn test_to_json_from_json_roundtrip() {
        let engine = PipelineEngine::new();
        engine.register(
            "search_pipeline",
            "Searches the workspace",
            sample_pipeline(),
            serde_json::json!({ "search_term": "default" }),
        );
        engine.register(
            "index_pipeline",
            "Indexes the workspace",
            Pipeline::new(),
            serde_json::json!({}),
        );

        let json = engine.to_json();
        assert!(json.is_array(), "to_json should produce an array");
        assert_eq!(json.as_array().unwrap().len(), 2);

        let restored = PipelineEngine::from_json(&json).expect("roundtrip should succeed");
        let names = restored.list();
        assert_eq!(names, vec!["index_pipeline", "search_pipeline"]);

        let template = restored.get("search_pipeline").expect("template exists");
        assert_eq!(template.description, "Searches the workspace");
        assert_eq!(template.default_params["search_term"], "default");
    }

    // ── Test 4: substitute_params replaces values ───────────────────────

    #[test]
    fn test_substitute_params_replaces_values() {
        let value = serde_json::json!({
            "query": "${param.search_term}",
            "limit": "${param.max_results}",
            "label": "Searching for ${param.search_term} now"
        });
        let params = serde_json::json!({
            "search_term": "hello world",
            "max_results": 50
        });

        let result = substitute_params(&value, &params);

        // Full placeholder → string value substituted.
        assert_eq!(result["query"], "hello world");
        // Full placeholder → numeric value stringified.
        assert_eq!(result["limit"], "50");
        // Inline placeholder within larger string.
        assert_eq!(result["label"], "Searching for hello world now");
    }

    // ── Test 5: substitute_params handles missing params gracefully ────

    #[test]
    fn test_substitute_params_missing_graceful() {
        let value = serde_json::json!({
            "query": "${param.missing}",
            "limit": 10,
            "nested": {
                "deep": "${param.also_missing}"
            }
        });
        let params = serde_json::json!({ "search_term": "hello" });

        let result = substitute_params(&value, &params);

        // Missing params leave the placeholder text untouched.
        assert_eq!(result["query"], "${param.missing}");
        assert_eq!(result["limit"], 10);
        assert_eq!(result["nested"]["deep"], "${param.also_missing}");
    }

    // ── Extra: substitute_params with non-string param values ───────────

    #[test]
    fn test_substitute_params_non_string_values() {
        let value = serde_json::json!({
            "enabled": "${param.flag}",
            "items": "${param.list}"
        });
        let params = serde_json::json!({
            "flag": true,
            "list": [1, 2, 3]
        });

        let result = substitute_params(&value, &params);
        assert_eq!(result["enabled"], "true");
        assert_eq!(result["items"], "[1,2,3]");
    }

    // ── Extra: get returns None for unregistered name ───────────────────

    #[test]
    fn test_get_unregistered_returns_none() {
        let engine = PipelineEngine::new();
        assert!(engine.get("nonexistent").is_none());
    }

    // ── Extra: register replaces existing template ──────────────────────

    #[test]
    fn test_register_replaces_existing() {
        let engine = PipelineEngine::new();
        engine.register(
            "my_pipeline",
            "Original",
            sample_pipeline(),
            serde_json::json!({}),
        );
        engine.register(
            "my_pipeline",
            "Updated",
            sample_pipeline(),
            serde_json::json!({}),
        );

        let names = engine.list();
        assert_eq!(names.len(), 1);
        let template = engine.get("my_pipeline").unwrap();
        assert_eq!(template.description, "Updated");
    }
}
