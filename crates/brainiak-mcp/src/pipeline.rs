//! Tool Pipeline — multi-step tool execution with dependency resolution.
//!
//! PIPE-6301: Allows chaining tool calls where step N depends on step N-1's
//! output. Supports template variable substitution and parallel execution
//! of independent steps.

use anyhow::Result;
use brainiak_core::ToolRequest;
use brainiak_indexer::IndexOutput;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A single step in a tool pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineStep {
    /// Step identifier (used by `depends_on` in later steps).
    pub id: String,
    /// Tool name to execute.
    pub tool: String,
    /// Input parameters as JSON. May contain template variables like
    /// `${step1.result.files[0]}` which are substituted from prior step outputs.
    pub input: Value,
    /// IDs of steps that must complete before this step can run.
    #[serde(default)]
    pub depends_on: Vec<String>,
}

/// A complete tool pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pipeline {
    /// Ordered list of steps.
    pub steps: Vec<PipelineStep>,
}

/// Result of a single pipeline step execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepResult {
    /// Step ID.
    pub id: String,
    /// Tool name that was executed.
    pub tool: String,
    /// Whether the step succeeded.
    pub success: bool,
    /// Tool response (on success) or error message (on failure).
    pub result: Value,
    /// Duration in milliseconds.
    pub duration_ms: u64,
}

/// Result of executing a complete pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineResult {
    /// Per-step results, keyed by step ID.
    pub steps: HashMap<String, StepResult>,
    /// Whether all steps succeeded.
    pub all_succeeded: bool,
    /// Total duration in milliseconds.
    pub total_duration_ms: u64,
    /// Step ID that failed (if any), causing pipeline abort.
    pub failed_at: Option<String>,
}

// ---------------------------------------------------------------------------
// Template substitution
// ---------------------------------------------------------------------------

/// Substitute template variables in a JSON value using prior step results.
///
/// Supported patterns:
/// - `${stepId.result}` — entire result of the step
/// - `${stepId.result.path.to.field}` — nested field access
/// - `${stepId.result.array[0]}` — array index access
fn substitute_templates(value: &Value, context: &HashMap<String, Value>) -> Value {
    match value {
        Value::String(s) => {
            if let Some(substituted) = substitute_string(s, context) {
                substituted
            } else {
                value.clone()
            }
        }
        Value::Object(obj) => {
            let mut new_obj = serde_json::Map::new();
            for (k, v) in obj {
                new_obj.insert(k.clone(), substitute_templates(v, context));
            }
            Value::Object(new_obj)
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| substitute_templates(v, context))
                .collect(),
        ),
        _ => value.clone(),
    }
}

/// Try to substitute a template string. Returns `Some(Value)` if the string
/// is a template, `None` if it's a plain string.
fn substitute_string(s: &str, context: &HashMap<String, Value>) -> Option<Value> {
    let trimmed = s.trim();
    if !trimmed.starts_with("${") || !trimmed.ends_with('}') {
        return None;
    }

    let inner = &trimmed[2..trimmed.len() - 1];
    let parts: Vec<&str> = inner.splitn(2, '.').collect();
    if parts.is_empty() {
        return None;
    }

    let step_id = parts[0];
    let step_result = context.get(step_id)?;

    if parts.len() == 1 {
        return Some(step_result.clone());
    }

    // Navigate the path
    let path = parts[1];
    let mut current = step_result;
    for segment in path.split('.') {
        let segment = segment.trim();
        if segment.is_empty() {
            continue;
        }
        // Check for array index: field[0]
        if let Some(bracket_start) = segment.find('[') {
            let field_name = &segment[..bracket_start];
            let index_str = &segment[bracket_start + 1..segment.len() - 1];
            if !field_name.is_empty() {
                current = current.get(field_name)?;
            }
            let idx: usize = index_str.parse().ok()?;
            current = current.get(idx)?;
        } else {
            current = current.get(segment)?;
        }
    }

    Some(current.clone())
}

// ---------------------------------------------------------------------------
// Topological sort
// ---------------------------------------------------------------------------

/// Sort pipeline steps in dependency order using topological sort.
/// Returns an error if there's a cycle.
fn topological_sort(steps: &[PipelineStep]) -> Result<Vec<usize>> {
    let id_to_idx: HashMap<&str, usize> = steps
        .iter()
        .enumerate()
        .map(|(i, s)| (s.id.as_str(), i))
        .collect();

    let mut in_degree = vec![0usize; steps.len()];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); steps.len()];

    for (i, step) in steps.iter().enumerate() {
        for dep in &step.depends_on {
            if let Some(&dep_idx) = id_to_idx.get(dep.as_str()) {
                adj[dep_idx].push(i);
                in_degree[i] += 1;
            } else {
                return Err(anyhow::anyhow!(
                    "Step '{}' depends on unknown step '{}'",
                    step.id,
                    dep
                ));
            }
        }
    }

    let mut queue: Vec<usize> = Vec::new();
    for (i, &deg) in in_degree.iter().enumerate() {
        if deg == 0 {
            queue.push(i);
        }
    }

    let mut order = Vec::with_capacity(steps.len());
    while let Some(u) = queue.first().copied() {
        queue.remove(0);
        order.push(u);
        for &v in &adj[u] {
            in_degree[v] -= 1;
            if in_degree[v] == 0 {
                queue.push(v);
            }
        }
    }

    if order.len() != steps.len() {
        return Err(anyhow::anyhow!("Pipeline has a dependency cycle"));
    }

    Ok(order)
}

/// Group steps into waves where all steps in a wave can run in parallel.
fn group_into_waves(steps: &[PipelineStep]) -> Result<Vec<Vec<usize>>> {
    let order = topological_sort(steps)?;
    let mut waves: Vec<Vec<usize>> = Vec::new();
    let mut completed: std::collections::HashSet<String> = std::collections::HashSet::new();

    let mut remaining: Vec<usize> = order;
    while !remaining.is_empty() {
        let mut wave = Vec::new();
        let mut next_remaining = Vec::new();

        for &idx in &remaining {
            let step = &steps[idx];
            let deps_met = step
                .depends_on
                .iter()
                .all(|d| completed.contains(d.as_str()));
            if deps_met {
                wave.push(idx);
            } else {
                next_remaining.push(idx);
            }
        }

        if wave.is_empty() {
            return Err(anyhow::anyhow!("Pipeline has a dependency cycle"));
        }

        for &idx in &wave {
            completed.insert(steps[idx].id.clone());
        }
        waves.push(wave);
        remaining = next_remaining;
    }

    Ok(waves)
}

// ---------------------------------------------------------------------------
// Pipeline execution
// ---------------------------------------------------------------------------

impl Pipeline {
    /// Create a new empty pipeline.
    pub fn new() -> Self {
        Self { steps: Vec::new() }
    }

    /// Add a step to the pipeline.
    pub fn step(mut self, id: impl Into<String>, tool: impl Into<String>, input: Value) -> Self {
        self.steps.push(PipelineStep {
            id: id.into(),
            tool: tool.into(),
            input,
            depends_on: Vec::new(),
        });
        self
    }

    /// Add a step with dependencies.
    pub fn step_with_deps(
        mut self,
        id: impl Into<String>,
        tool: impl Into<String>,
        input: Value,
        depends_on: Vec<String>,
    ) -> Self {
        self.steps.push(PipelineStep {
            id: id.into(),
            tool: tool.into(),
            input,
            depends_on,
        });
        self
    }

    /// Execute the pipeline using the provided tool registry for dispatch.
    ///
    /// Steps with satisfied dependencies run in parallel within each wave.
    /// A failed step aborts the pipeline.
    pub async fn execute(
        &self,
        registry: &crate::registry::ToolRegistry,
        index: Arc<IndexOutput>,
        project_id: Option<String>,
        db_path: String,
    ) -> Result<PipelineResult> {
        let start = std::time::Instant::now();
        let waves = group_into_waves(&self.steps)?;
        let mut results: HashMap<String, StepResult> = HashMap::new();
        let mut context: HashMap<String, Value> = HashMap::new();
        let mut failed_at: Option<String> = None;

        for wave in &waves {
            // Execute all steps in this wave in parallel
            let mut handles = Vec::new();

            for &idx in wave {
                let step = self.steps[idx].clone();
                let input = substitute_templates(&step.input, &context);
                let registry_ref = registry;
                let index_clone = index.clone();
                let project_id_clone = project_id.clone();
                let db_path_clone = db_path.clone();

                handles.push(async move {
                    let step_start = std::time::Instant::now();
                    let request = ToolRequest {
                        tool: step.tool.clone(),
                        args: input,
                        workspace_id: String::new(),
                        project_id: None,
                        request_id: uuid::Uuid::new_v4().to_string(),
                    };

                    let result = registry_ref
                        .dispatch(
                            &step.tool,
                            Arc::new(request),
                            index_clone,
                            project_id_clone,
                            db_path_clone,
                        )
                        .await;

                    let duration_ms = step_start.elapsed().as_millis() as u64;

                    match result {
                        Some(Ok(resp)) => {
                            let result_value = serde_json::to_value(&resp).unwrap_or(Value::Null);
                            (step.id, step.tool, true, result_value, duration_ms)
                        }
                        Some(Err(e)) => (
                            step.id.clone(),
                            step.tool.clone(),
                            false,
                            Value::String(e.to_string()),
                            duration_ms,
                        ),
                        None => (
                            step.id.clone(),
                            step.tool.clone(),
                            false,
                            Value::String(format!("Unknown tool: {}", step.tool)),
                            duration_ms,
                        ),
                    }
                });
            }

            // Wait for all steps in the wave
            let wave_results = futures_util::future::join_all(handles).await;

            for (step_id, tool_name, success, result_value, duration_ms) in wave_results {
                let sr = StepResult {
                    id: step_id.clone(),
                    tool: tool_name,
                    success,
                    result: result_value.clone(),
                    duration_ms,
                };

                if !success {
                    failed_at = Some(step_id.clone());
                }

                // Store result for template substitution in later steps
                context.insert(step_id.clone(), result_value);
                results.insert(step_id, sr);
            }

            // If any step failed, abort the pipeline
            if failed_at.is_some() {
                break;
            }
        }

        let all_succeeded = failed_at.is_none();
        let total_duration_ms = start.elapsed().as_millis() as u64;

        Ok(PipelineResult {
            steps: results,
            all_succeeded,
            total_duration_ms,
            failed_at,
        })
    }
}

impl Default for Pipeline {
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

    #[test]
    fn test_substitute_string_simple() {
        let mut ctx = HashMap::new();
        ctx.insert(
            "step1".to_string(),
            serde_json::json!({"result": {"files": ["a.rs", "b.rs"]}}),
        );

        let result = substitute_string("${step1.result.files[0]}", &ctx);
        assert_eq!(result, Some(serde_json::json!("a.rs")));
    }

    #[test]
    fn test_substitute_string_nested() {
        let mut ctx = HashMap::new();
        ctx.insert(
            "s1".to_string(),
            serde_json::json!({"result": {"data": {"value": 42}}}),
        );

        let result = substitute_string("${s1.result.data.value}", &ctx);
        assert_eq!(result, Some(serde_json::json!(42)));
    }

    #[test]
    fn test_substitute_string_no_template() {
        let ctx = HashMap::new();
        let result = substitute_string("plain string", &ctx);
        assert_eq!(result, None);
    }

    #[test]
    fn test_substitute_templates_in_object() {
        let mut ctx = HashMap::new();
        ctx.insert("s1".to_string(), serde_json::json!({"result": "hello"}));

        let input = serde_json::json!({
            "query": "${s1.result}",
            "limit": 10
        });

        let result = substitute_templates(&input, &ctx);
        assert_eq!(result["query"], serde_json::json!("hello"));
        assert_eq!(result["limit"], 10);
    }

    #[test]
    fn test_topological_sort_linear() {
        let steps = vec![
            PipelineStep {
                id: "a".into(),
                tool: "t1".into(),
                input: Value::Null,
                depends_on: vec![],
            },
            PipelineStep {
                id: "b".into(),
                tool: "t2".into(),
                input: Value::Null,
                depends_on: vec!["a".into()],
            },
            PipelineStep {
                id: "c".into(),
                tool: "t3".into(),
                input: Value::Null,
                depends_on: vec!["b".into()],
            },
        ];

        let order = topological_sort(&steps).unwrap();
        assert_eq!(order, vec![0, 1, 2]);
    }

    #[test]
    fn test_topological_sort_parallel() {
        let steps = vec![
            PipelineStep {
                id: "a".into(),
                tool: "t1".into(),
                input: Value::Null,
                depends_on: vec![],
            },
            PipelineStep {
                id: "b".into(),
                tool: "t2".into(),
                input: Value::Null,
                depends_on: vec![],
            },
            PipelineStep {
                id: "c".into(),
                tool: "t3".into(),
                input: Value::Null,
                depends_on: vec!["a".into(), "b".into()],
            },
        ];

        let order = topological_sort(&steps).unwrap();
        // a and b should come before c
        let c_pos = order.iter().position(|&x| x == 2).unwrap();
        let a_pos = order.iter().position(|&x| x == 0).unwrap();
        let b_pos = order.iter().position(|&x| x == 1).unwrap();
        assert!(a_pos < c_pos);
        assert!(b_pos < c_pos);
    }

    #[test]
    fn test_topological_sort_cycle_detected() {
        let steps = vec![
            PipelineStep {
                id: "a".into(),
                tool: "t1".into(),
                input: Value::Null,
                depends_on: vec!["b".into()],
            },
            PipelineStep {
                id: "b".into(),
                tool: "t2".into(),
                input: Value::Null,
                depends_on: vec!["a".into()],
            },
        ];

        let result = topological_sort(&steps);
        assert!(result.is_err());
    }

    #[test]
    fn test_group_into_waves() {
        let steps = vec![
            PipelineStep {
                id: "a".into(),
                tool: "t1".into(),
                input: Value::Null,
                depends_on: vec![],
            },
            PipelineStep {
                id: "b".into(),
                tool: "t2".into(),
                input: Value::Null,
                depends_on: vec![],
            },
            PipelineStep {
                id: "c".into(),
                tool: "t3".into(),
                input: Value::Null,
                depends_on: vec!["a".into(), "b".into()],
            },
        ];

        let waves = group_into_waves(&steps).unwrap();
        assert_eq!(waves.len(), 2);
        assert_eq!(waves[0].len(), 2); // a and b in parallel
        assert_eq!(waves[1].len(), 1); // c after both
    }

    #[test]
    fn test_pipeline_builder() {
        let p = Pipeline::new()
            .step(
                "s1",
                "search_workspace",
                serde_json::json!({"query": "test"}),
            )
            .step_with_deps(
                "s2",
                "find_symbol",
                serde_json::json!({"symbol": "${s1.result}"}),
                vec!["s1".into()],
            );

        assert_eq!(p.steps.len(), 2);
        assert!(p.steps[1].depends_on.contains(&"s1".to_string()));
    }

    #[test]
    fn test_unknown_dependency_errors() {
        let steps = vec![PipelineStep {
            id: "a".into(),
            tool: "t1".into(),
            input: Value::Null,
            depends_on: vec!["nonexistent".into()],
        }];

        let result = topological_sort(&steps);
        assert!(result.is_err());
    }
}
