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

/// Condition for conditional step execution in a pipeline.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub enum Condition {
    /// Always execute the step (default).
    #[default]
    Always,
    /// Execute only if a prior step's output contains the given string.
    IfOutputContains {
        step: String,
        field: String,
        value: String,
    },
    /// Execute only if a prior step's output equals the given value.
    IfOutputEquals {
        step: String,
        field: String,
        value: serde_json::Value,
    },
    /// Execute only if the named prior step succeeded.
    IfStepSucceeded { step: String },
}

/// Error handling policy for a pipeline step.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub enum OnError {
    /// Abort the entire pipeline (default).
    #[default]
    Abort,
    /// Skip this step and continue.
    Skip,
    /// Retry up to N times with exponential backoff.
    Retry { max_retries: u32, backoff_ms: u64 },
}

/// A single step in a tool pipeline.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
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
    /// Condition that determines whether this step executes.
    #[serde(default)]
    pub condition: Condition,
    /// Error handling policy for this step.
    #[serde(default)]
    pub on_error: OnError,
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
    /// Number of retries attempted (0 if first attempt succeeded).
    #[serde(default)]
    pub retry_count: u32,
    /// Last error message if the step failed (None on success).
    #[serde(default)]
    pub last_error: Option<String>,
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

/// Retry policy for pipeline step execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryPolicy {
    /// Maximum number of retry attempts.
    pub max_retries: u32,
    /// Base backoff in milliseconds (doubled each retry).
    pub backoff_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: 3,
            backoff_ms: 100,
        }
    }
}

/// Pipeline DSL wrapper for JSON deserialization.
///
/// Allows deserializing a pipeline from JSON with a top-level `pipeline` key:
/// ```json
/// { "pipeline": { "steps": [...] } }
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PipelineDsl {
    /// The pipeline definition.
    pub pipeline: Pipeline,
}

impl PipelineDsl {
    /// Deserialize a pipeline DSL from a JSON string.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        Self::from_value(value)
    }

    /// Deserialize a pipeline DSL from a serde_json::Value.
    pub fn from_value(value: serde_json::Value) -> Result<Self> {
        let dsl: Self = serde_json::from_value(value)?;
        Ok(dsl)
    }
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
// Condition evaluation
// ---------------------------------------------------------------------------

/// Navigate a dot-separated path within a JSON value.
///
/// The path `""` returns the entire value.
/// Paths like `"result.data.value"` navigate nested objects.
fn navigate_field<'a>(value: &'a Value, field: &str) -> Option<&'a Value> {
    if field.is_empty() {
        return Some(value);
    }
    let mut current = value;
    for segment in field.split('.') {
        let segment = segment.trim();
        if segment.is_empty() {
            continue;
        }
        current = current.get(segment)?;
    }
    Some(current)
}

/// Evaluate a pipeline step condition against prior step results.
///
/// Returns `true` if the step should execute, `false` if it should be skipped.
pub fn evaluate_condition(
    condition: &Condition,
    context: &HashMap<String, Value>,
    results: &HashMap<String, StepResult>,
) -> bool {
    match condition {
        Condition::Always => true,
        Condition::IfOutputContains { step, field, value } => {
            // Step must have succeeded
            if !results.get(step).is_some_and(|sr| sr.success) {
                return false;
            }
            // Check output contains the value
            context
                .get(step)
                .and_then(|output| navigate_field(output, field))
                .is_some_and(|v| v.as_str().is_some_and(|s| s.contains(value.as_str())))
        }
        Condition::IfOutputEquals { step, field, value } => {
            if !results.get(step).is_some_and(|sr| sr.success) {
                return false;
            }
            context
                .get(step)
                .and_then(|output| navigate_field(output, field))
                == Some(value)
        }
        Condition::IfStepSucceeded { step } => results.get(step).is_some_and(|sr| sr.success),
    }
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
            ..Default::default()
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
            ..Default::default()
        });
        self
    }

    /// DOT-6604: Generate a Graphviz DOT representation of the pipeline.
    ///
    /// Produces a DOT graph where each step is a node and dependencies are
    /// edges. Node styling encodes additional metadata:
    /// - **Fill color** reflects the `on_error` policy:
    ///   - `Abort` → red
    ///   - `Skip` → orange
    ///   - `Retry` → yellow
    ///   - (default / no error policy override) → lightblue
    /// - **Border style** is `dashed` for conditional steps (non-`Always`).
    pub fn to_dot_graph(&self) -> String {
        let mut out = String::new();
        out.push_str("digraph pipeline {\n");
        out.push_str("    rankdir=LR;\n");
        out.push_str("    node [shape=box, style=filled];\n");
        out.push('\n');

        // Emit nodes
        for step in &self.steps {
            let fillcolor = match &step.on_error {
                OnError::Abort => "red",
                OnError::Skip => "orange",
                OnError::Retry { .. } => "yellow",
            };
            let style = if step.condition != Condition::Always {
                "filled,dashed"
            } else {
                "filled"
            };
            // Escape backslashes in the label for DOT
            out.push_str(&format!(
                "    \"{}\" [label=\"{}\\n({})\", fillcolor={}, style=\"{}\"];\n",
                step.id, step.id, step.tool, fillcolor, style
            ));
        }
        out.push('\n');

        // Emit edges for dependencies
        for step in &self.steps {
            for dep in &step.depends_on {
                out.push_str(&format!(
                    "    \"{}\" -> \"{}\" [label=\"depends_on\"];\n",
                    dep, step.id
                ));
            }
        }

        out.push_str("}\n");
        out
    }

    /// Execute the pipeline using the provided tool registry for dispatch.
    ///
    /// Steps with satisfied dependencies run in parallel within each wave.
    /// Steps whose condition evaluates to false are skipped.
    /// On failure, the step's `on_error` policy determines whether the
    /// pipeline aborts, skips the step, or retries with exponential backoff.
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
            let mut handles = Vec::new();
            let mut skipped: Vec<(String, String)> = Vec::new();

            for &idx in wave {
                let step = self.steps[idx].clone();

                // Evaluate condition — skip if not met
                if !evaluate_condition(&step.condition, &context, &results) {
                    skipped.push((step.id.clone(), step.tool.clone()));
                    continue;
                }

                let input = substitute_templates(&step.input, &context);
                let on_error = step.on_error.clone();
                let registry_ref = registry;
                let index_clone = index.clone();
                let project_id_clone = project_id.clone();
                let db_path_clone = db_path.clone();

                handles.push(async move {
                    let step_start = std::time::Instant::now();
                    let step_id = step.id.clone();
                    let step_tool = step.tool.clone();

                    // First attempt
                    let request = ToolRequest {
                        tool: step.tool.clone(),
                        args: input.clone(),
                        workspace_id: String::new(),
                        project_id: None,
                        request_id: uuid::Uuid::new_v4().to_string(),
                    };

                    let result = registry_ref
                        .dispatch(
                            &step.tool,
                            Arc::new(request),
                            index_clone.clone(),
                            project_id_clone.clone(),
                            db_path_clone.clone(),
                        )
                        .await;

                    let (mut success, mut result_value, mut last_error) = match result {
                        Some(Ok(resp)) => (
                            true,
                            serde_json::to_value(&resp).unwrap_or(Value::Null),
                            None,
                        ),
                        Some(Err(e)) => (false, Value::String(e.to_string()), Some(e.to_string())),
                        None => (
                            false,
                            Value::String(format!("Unknown tool: {}", step.tool)),
                            Some(format!("Unknown tool: {}", step.tool)),
                        ),
                    };

                    let mut retry_count = 0u32;

                    // Retry with exponential backoff if OnError::Retry
                    if !success
                        && let OnError::Retry {
                            max_retries,
                            backoff_ms,
                        } = &on_error
                    {
                        for attempt in 0..*max_retries {
                            let backoff = *backoff_ms * 2u64.pow(attempt);
                            tokio::time::sleep(std::time::Duration::from_millis(backoff)).await;
                            retry_count = attempt + 1;

                            let request = ToolRequest {
                                tool: step.tool.clone(),
                                args: input.clone(),
                                workspace_id: String::new(),
                                project_id: None,
                                request_id: uuid::Uuid::new_v4().to_string(),
                            };

                            let retry_result = registry_ref
                                .dispatch(
                                    &step.tool,
                                    Arc::new(request),
                                    index_clone.clone(),
                                    project_id_clone.clone(),
                                    db_path_clone.clone(),
                                )
                                .await;

                            match retry_result {
                                Some(Ok(resp)) => {
                                    result_value =
                                        serde_json::to_value(&resp).unwrap_or(Value::Null);
                                    last_error = None;
                                    success = true;
                                    break;
                                }
                                Some(Err(e2)) => {
                                    result_value = Value::String(e2.to_string());
                                    last_error = Some(e2.to_string());
                                }
                                None => {
                                    let msg = format!("Unknown tool: {}", step.tool);
                                    result_value = Value::String(msg.clone());
                                    last_error = Some(msg);
                                }
                            }
                        }
                    }

                    let duration_ms = step_start.elapsed().as_millis() as u64;
                    (
                        step_id,
                        step_tool,
                        success,
                        result_value,
                        duration_ms,
                        retry_count,
                        last_error,
                        on_error,
                    )
                });
            }

            // Wait for all steps in the wave
            let wave_results = futures_util::future::join_all(handles).await;

            for (
                step_id,
                tool_name,
                success,
                result_value,
                duration_ms,
                retry_count,
                last_error,
                on_error,
            ) in wave_results
            {
                let sr = StepResult {
                    id: step_id.clone(),
                    tool: tool_name,
                    success,
                    result: result_value.clone(),
                    duration_ms,
                    retry_count,
                    last_error,
                };

                if !success {
                    match &on_error {
                        OnError::Abort => {
                            failed_at = Some(step_id.clone());
                        }
                        OnError::Skip => {
                            // Don't set failed_at — continue pipeline
                        }
                        OnError::Retry { .. } => {
                            // Retries exhausted — abort pipeline
                            failed_at = Some(step_id.clone());
                        }
                    }
                }

                // Store result for template substitution in later steps
                context.insert(step_id.clone(), result_value);
                results.insert(step_id, sr);
            }

            // Record skipped steps
            for (step_id, tool_name) in skipped {
                let sr = StepResult {
                    id: step_id.clone(),
                    tool: tool_name,
                    success: false,
                    result: Value::String("skipped: condition not met".to_string()),
                    duration_ms: 0,
                    retry_count: 0,
                    last_error: None,
                };
                results.insert(step_id, sr);
            }

            // If any step failed with Abort/Retry-exhausted, stop the pipeline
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

    /// Execute the pipeline with a retry policy applied to all steps.
    ///
    /// This wraps each step's execution with the given retry policy,
    /// overriding any per-step `on_error` setting.
    pub async fn execute_with_retry(
        &self,
        registry: &crate::registry::ToolRegistry,
        index: Arc<IndexOutput>,
        project_id: Option<String>,
        db_path: String,
        retry_policy: RetryPolicy,
    ) -> Result<PipelineResult> {
        let mut pipeline = self.clone();
        for step in &mut pipeline.steps {
            step.on_error = OnError::Retry {
                max_retries: retry_policy.max_retries,
                backoff_ms: retry_policy.backoff_ms,
            };
        }
        pipeline.execute(registry, index, project_id, db_path).await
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
                ..Default::default()
            },
            PipelineStep {
                id: "b".into(),
                tool: "t2".into(),
                input: Value::Null,
                depends_on: vec!["a".into()],
                ..Default::default()
            },
            PipelineStep {
                id: "c".into(),
                tool: "t3".into(),
                input: Value::Null,
                depends_on: vec!["b".into()],
                ..Default::default()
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
                ..Default::default()
            },
            PipelineStep {
                id: "b".into(),
                tool: "t2".into(),
                input: Value::Null,
                depends_on: vec![],
                ..Default::default()
            },
            PipelineStep {
                id: "c".into(),
                tool: "t3".into(),
                input: Value::Null,
                depends_on: vec!["a".into(), "b".into()],
                ..Default::default()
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
                ..Default::default()
            },
            PipelineStep {
                id: "b".into(),
                tool: "t2".into(),
                input: Value::Null,
                depends_on: vec!["a".into()],
                ..Default::default()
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
                ..Default::default()
            },
            PipelineStep {
                id: "b".into(),
                tool: "t2".into(),
                input: Value::Null,
                depends_on: vec![],
                ..Default::default()
            },
            PipelineStep {
                id: "c".into(),
                tool: "t3".into(),
                input: Value::Null,
                depends_on: vec!["a".into(), "b".into()],
                ..Default::default()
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
            ..Default::default()
        }];

        let result = topological_sort(&steps);
        assert!(result.is_err());
    }

    // -----------------------------------------------------------------------
    // DSL-6401: Condition tests
    // -----------------------------------------------------------------------

    #[test]
    fn test_condition_default_is_always() {
        assert_eq!(Condition::default(), Condition::Always);
    }

    #[test]
    fn test_condition_always_evaluates_true() {
        let context = HashMap::new();
        let results = HashMap::new();
        assert!(evaluate_condition(&Condition::Always, &context, &results));
    }

    #[test]
    fn test_condition_if_step_succeeded() {
        let context = HashMap::new();
        let mut results = HashMap::new();
        results.insert(
            "s1".to_string(),
            StepResult {
                id: "s1".to_string(),
                tool: "t1".to_string(),
                success: true,
                result: Value::Null,
                duration_ms: 10,
                retry_count: 0,
                last_error: None,
            },
        );

        let cond = Condition::IfStepSucceeded { step: "s1".into() };
        assert!(evaluate_condition(&cond, &context, &results));

        let cond_missing = Condition::IfStepSucceeded { step: "s2".into() };
        assert!(!evaluate_condition(&cond_missing, &context, &results));

        // Failed step should not satisfy condition
        let mut results_fail = HashMap::new();
        results_fail.insert(
            "s1".to_string(),
            StepResult {
                id: "s1".to_string(),
                tool: "t1".to_string(),
                success: false,
                result: Value::String("error".to_string()),
                duration_ms: 10,
                retry_count: 0,
                last_error: Some("error".to_string()),
            },
        );
        assert!(!evaluate_condition(&cond, &context, &results_fail));
    }

    #[test]
    fn test_condition_if_output_contains() {
        let mut context = HashMap::new();
        context.insert(
            "s1".to_string(),
            serde_json::json!({"result": "hello world"}),
        );

        let mut results = HashMap::new();
        results.insert(
            "s1".to_string(),
            StepResult {
                id: "s1".to_string(),
                tool: "t1".to_string(),
                success: true,
                result: serde_json::json!({"result": "hello world"}),
                duration_ms: 10,
                retry_count: 0,
                last_error: None,
            },
        );

        let cond = Condition::IfOutputContains {
            step: "s1".to_string(),
            field: "result".to_string(),
            value: "hello".to_string(),
        };
        assert!(evaluate_condition(&cond, &context, &results));

        let cond2 = Condition::IfOutputContains {
            step: "s1".to_string(),
            field: "result".to_string(),
            value: "goodbye".to_string(),
        };
        assert!(!evaluate_condition(&cond2, &context, &results));
    }

    #[test]
    fn test_condition_if_output_equals() {
        let mut context = HashMap::new();
        context.insert(
            "s1".to_string(),
            serde_json::json!({"status": "ok", "count": 42}),
        );

        let mut results = HashMap::new();
        results.insert(
            "s1".to_string(),
            StepResult {
                id: "s1".to_string(),
                tool: "t1".to_string(),
                success: true,
                result: serde_json::json!({"status": "ok", "count": 42}),
                duration_ms: 10,
                retry_count: 0,
                last_error: None,
            },
        );

        let cond = Condition::IfOutputEquals {
            step: "s1".to_string(),
            field: "status".to_string(),
            value: serde_json::json!("ok"),
        };
        assert!(evaluate_condition(&cond, &context, &results));

        let cond2 = Condition::IfOutputEquals {
            step: "s1".to_string(),
            field: "count".to_string(),
            value: serde_json::json!(42),
        };
        assert!(evaluate_condition(&cond2, &context, &results));

        let cond3 = Condition::IfOutputEquals {
            step: "s1".to_string(),
            field: "count".to_string(),
            value: serde_json::json!(99),
        };
        assert!(!evaluate_condition(&cond3, &context, &results));
    }

    #[test]
    fn test_navigate_field() {
        let value = serde_json::json!({
            "result": {
                "data": {
                    "value": 42
                }
            }
        });

        assert_eq!(navigate_field(&value, ""), Some(&value));
        assert_eq!(
            navigate_field(&value, "result.data.value"),
            Some(&serde_json::json!(42))
        );
        assert_eq!(
            navigate_field(&value, "result.data"),
            Some(&serde_json::json!({"value": 42}))
        );
        assert_eq!(navigate_field(&value, "nonexistent"), None);
    }

    // -----------------------------------------------------------------------
    // PIPE-6404: OnError and RetryPolicy tests
    // -----------------------------------------------------------------------

    #[test]
    fn test_on_error_default_is_abort() {
        assert_eq!(OnError::default(), OnError::Abort);
    }

    #[test]
    fn test_retry_policy_default() {
        let policy = RetryPolicy::default();
        assert_eq!(policy.max_retries, 3);
        assert_eq!(policy.backoff_ms, 100);
    }

    #[test]
    fn test_pipeline_step_default() {
        let step = PipelineStep::default();
        assert_eq!(step.id, "");
        assert_eq!(step.tool, "");
        assert_eq!(step.input, Value::Null);
        assert!(step.depends_on.is_empty());
        assert_eq!(step.condition, Condition::Always);
        assert_eq!(step.on_error, OnError::Abort);
    }

    #[test]
    fn test_pipeline_dsl_from_json() {
        let json = r#"{
            "pipeline": {
                "steps": [
                    {
                        "id": "s1",
                        "tool": "search",
                        "input": {"query": "test"}
                    },
                    {
                        "id": "s2",
                        "tool": "find",
                        "input": {},
                        "depends_on": ["s1"],
                        "condition": {
                            "IfStepSucceeded": { "step": "s1" }
                        },
                        "on_error": "Skip"
                    }
                ]
            }
        }"#;

        let dsl = PipelineDsl::from_json(json).unwrap();
        assert_eq!(dsl.pipeline.steps.len(), 2);
        assert_eq!(dsl.pipeline.steps[0].id, "s1");
        assert_eq!(dsl.pipeline.steps[0].condition, Condition::Always);
        assert_eq!(dsl.pipeline.steps[0].on_error, OnError::Abort);
        assert_eq!(dsl.pipeline.steps[1].id, "s2");
        assert_eq!(dsl.pipeline.steps[1].on_error, OnError::Skip);
        assert!(matches!(
            &dsl.pipeline.steps[1].condition,
            Condition::IfStepSucceeded { step } if step == "s1"
        ));
    }

    #[test]
    fn test_pipeline_dsl_from_value() {
        let value = serde_json::json!({
            "pipeline": {
                "steps": [
                    {
                        "id": "x",
                        "tool": "t",
                        "input": null,
                        "on_error": {"Retry": {"max_retries": 5, "backoff_ms": 200}}
                    }
                ]
            }
        });

        let dsl = PipelineDsl::from_value(value).unwrap();
        assert_eq!(dsl.pipeline.steps.len(), 1);
        assert_eq!(
            dsl.pipeline.steps[0].on_error,
            OnError::Retry {
                max_retries: 5,
                backoff_ms: 200
            }
        );
    }

    #[test]
    fn test_pipeline_dsl_invalid_json_errors() {
        let result = PipelineDsl::from_json("not valid json");
        assert!(result.is_err());
    }

    // -----------------------------------------------------------------------
    // DOT-6604: DOT graph export tests
    // -----------------------------------------------------------------------

    #[test]
    fn test_dot_graph_simple_linear_pipeline() {
        let pipeline = Pipeline::new()
            .step(
                "s1",
                "search_workspace",
                serde_json::json!({"query": "test"}),
            )
            .step_with_deps(
                "s2",
                "find_symbol",
                serde_json::json!({}),
                vec!["s1".into()],
            );

        let dot = pipeline.to_dot_graph();

        // Basic structure
        assert!(dot.starts_with("digraph pipeline {"));
        assert!(dot.contains("rankdir=LR;"));
        assert!(dot.contains("node [shape=box, style=filled]"));

        // Both nodes present with correct labels
        assert!(dot.contains("\"s1\" [label=\"s1\\n(search_workspace)\""));
        assert!(dot.contains("\"s2\" [label=\"s2\\n(find_symbol)\""));

        // Edge from s1 to s2
        assert!(dot.contains("\"s1\" -> \"s2\" [label=\"depends_on\"]"));

        // Default on_error is Abort → red fill
        assert!(dot.contains("fillcolor=red"));
    }

    #[test]
    fn test_dot_graph_parallel_steps() {
        let pipeline = Pipeline::new()
            .step("a", "search_workspace", Value::Null)
            .step("b", "find_symbol", Value::Null)
            .step_with_deps("c", "get_file", Value::Null, vec!["a".into(), "b".into()]);

        let dot = pipeline.to_dot_graph();

        // Two edges: a→c and b→c
        assert!(dot.contains("\"a\" -> \"c\" [label=\"depends_on\"]"));
        assert!(dot.contains("\"b\" -> \"c\" [label=\"depends_on\"]"));

        // No edge between a and b (they're parallel)
        assert!(!dot.contains("\"a\" -> \"b\""));
        assert!(!dot.contains("\"b\" -> \"a\""));
    }

    #[test]
    fn test_dot_graph_conditions_and_error_policies() {
        let mut pipeline = Pipeline::new();

        // Step with condition → dashed border
        pipeline.steps.push(PipelineStep {
            id: "cond_step".into(),
            tool: "search_workspace".into(),
            input: Value::Null,
            depends_on: vec![],
            condition: Condition::IfStepSucceeded {
                step: "prev".into(),
            },
            on_error: OnError::Skip,
        });

        // Step with Retry → yellow fill
        pipeline.steps.push(PipelineStep {
            id: "retry_step".into(),
            tool: "find_symbol".into(),
            input: Value::Null,
            depends_on: vec!["cond_step".into()],
            condition: Condition::Always,
            on_error: OnError::Retry {
                max_retries: 3,
                backoff_ms: 100,
            },
        });

        // Step with Abort → red fill, no condition → solid border
        pipeline.steps.push(PipelineStep {
            id: "abort_step".into(),
            tool: "get_file".into(),
            input: Value::Null,
            depends_on: vec!["retry_step".into()],
            condition: Condition::Always,
            on_error: OnError::Abort,
        });

        let dot = pipeline.to_dot_graph();

        // Conditional step has dashed style
        assert!(dot.contains("style=\"filled,dashed\""));

        // Non-conditional steps have solid style
        assert!(dot.contains("style=\"filled\""));

        // Skip → orange, Retry → yellow, Abort → red
        assert!(dot.contains("fillcolor=orange"));
        assert!(dot.contains("fillcolor=yellow"));
        assert!(dot.contains("fillcolor=red"));
    }
}
