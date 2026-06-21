# Sprint 41: Tool Runtime & Multi-Turn Tool Loop

> **Date:** 2026-06-20
> **Sprint:** 41
> **Theme:** Wire tool runtime end-to-end with multi-turn tool call loop
> **Duration:** 2 weeks
> **Dependencies:** Sprint 40 (Policy Engine)
> **Status:** ✅ Complete
> **Audit Reference:** Tool Runtime 4.0/10

---

## 1. Executive Summary

The audit found that the entire `tools/` module is completely disconnected from the request path. `ToolExecutor::execute()` is marked `#[allow(dead_code)]`. The multi-turn tool call loop is entirely absent. No production `ToolRegistry` exists — only test-only registrations.

This sprint wires the tool runtime into the pipeline, implements the multi-turn tool call loop, builds a production tool registry, and adds streaming tool call support.

---

## 2. Goals & Objectives

| # | Goal | KPI | Audit Gap Addressed |
|---|------|-----|---------------------|
| G1 | Wire tool profile selection (step 11) | Tools filtered per agent type | Tool #1 |
| G2 | Wire tool loop execution (step 15) | Multi-turn tool call loop works | Tool #2 |
| G3 | Build production `ToolRegistry` | Real tool definitions registered | Tool #3 |
| G4 | Complete JSON Schema validation | Full schema validation (types, patterns, enums) | Tool #4 |
| G5 | Wire `Redactor::redact_output()` into tool results | Tool results redacted before provider | Tool #5 |
| G6 | Add streaming `tool_calls` delta support | Streaming tool calls work | Tool #6 |
| G7 | Implement real tool execution | `read_file`, `grep_search`, `list_dir`, `apply_patch` work | Tool #7 |

---

## 3. Tickets

### UX-4101: Wire Tool Profile Selection (Step 11)

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/tools/profiles.rs`

**Description:**

Select the allowed tool profile based on the resolved workspace and task type:

```rust
// Step 11: Select allowed tool profile
let tool_profile = self.tool_runtime.select_profile(&workspace, &task_type);
let allowed_tools = tool_profile.allowed_tools();
// Filter canonical.tools to only allowed tools
canonical.tools.retain(|t| allowed_tools.contains(&t.function.name.as_str()));
```

**Acceptance Criteria:**
- Tool profile is selected based on workspace and task type
- Only allowed tools are sent to the provider
- `tools_injected` telemetry field is populated

---

### UX-4102: Wire Tool Loop Execution (Step 15)

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/pipeline/mod.rs`
- `crates/brainiak-gateway/src/tools/executor.rs`

**Description:**

Implement the multi-turn tool call loop:

```rust
// Step 15: Execute tool loop if tool calls occur
let mut messages = canonical.messages.clone();
loop {
    let response = provider.chat(&canonical_with_messages).await?;
    if response.finish_reason != "tool_calls" {
        break; // No more tool calls, return response
    }
    // Parse tool calls from response
    let tool_calls = parse_tool_calls(&response)?;
    // Validate and execute each tool call
    for call in &tool_calls {
        let validation = self.tool_validator.validate(call, &workspace)?;
        if validation.requires_approval {
            return Err(GatewayError::approval_required(call));
        }
        let result = self.tool_executor.execute(call, &workspace)?;
        // Redact tool result
        let redacted_result = self.redactor.redact_output(&result)?;
        // Append tool result to messages
        messages.push(ToolResultMessage { tool_call_id: call.id, content: redacted_result });
    }
    // Send updated messages back to provider for next turn
}
```

**Acceptance Criteria:**
- Multi-turn tool call loop is implemented
- Tool calls are validated before execution
- Tool results are redacted before being sent back to provider
- Loop terminates when `finish_reason != "tool_calls"` or max iterations reached
- Max iterations configurable (default: 10)

---

### UX-4103: Build Production `ToolRegistry`

**Priority:** P0
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/tools/registry.rs`
- `crates/brainiak-gateway/src/tools/production_registry.rs` (new)

**Description:**

Replace test-only registrations with real tool definitions:

```rust
pub fn build_production_registry() -> ToolRegistry {
    let mut registry = ToolRegistry::new();
    
    registry.register(ToolDefinition {
        name: "read_file",
        description: "Read a file within the workspace",
        parameters: json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
        category: ToolCategory::FileSystem,
        destructive: false,
        requires_approval: false,
    });
    
    registry.register(ToolDefinition {
        name: "grep_search",
        description: "Search for a pattern in files",
        parameters: json!({"type": "object", "properties": {"pattern": {"type": "string"}, "path": {"type": "string"}}, "required": ["pattern"]}),
        category: ToolCategory::Search,
        destructive: false,
        requires_approval: false,
    });
    
    registry.register(ToolDefinition {
        name: "list_dir",
        description: "List directory contents",
        parameters: json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}),
        category: ToolCategory::FileSystem,
        destructive: false,
        requires_approval: false,
    });
    
    registry.register(ToolDefinition {
        name: "apply_patch",
        description: "Apply a patch to a file",
        parameters: json!({"type": "object", "properties": {"path": {"type": "string"}, "patch": {"type": "string"}}, "required": ["path", "patch"]}),
        category: ToolCategory::CodeEdit,
        destructive: true,
        requires_approval: true,
    });
    
    registry.register(ToolDefinition {
        name: "run_command",
        description: "Run a shell command (requires approval)",
        parameters: json!({"type": "object", "properties": {"command": {"type": "string"}}, "required": ["command"]}),
        category: ToolCategory::Command,
        destructive: true,
        requires_approval: true,
    });
    
    registry
}
```

**Acceptance Criteria:**
- Production registry has at least 5 tools registered
- Each tool has proper JSON Schema, category, destructive flag, and approval flag
- `apply_patch` and `run_command` require approval
- `read_file`, `grep_search`, `list_dir` are read-only

---

### UX-4104: Complete JSON Schema Validation

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/tools/validation.rs`
- `crates/brainiak-gateway/Cargo.toml` (add `jsonschema` crate)

**Description:**

Replace the required-only schema check with full JSON Schema validation:

```rust
use jsonschema::JSONSchema;

fn check_args_match_schema(args: &Value, schema: &Value) -> Result<()> {
    let compiled = JSONSchema::compile(schema)?;
    if !compiled.validate(args).is_valid() {
        return Err(ValidationError::SchemaMismatch);
    }
    Ok(())
}
```

**Acceptance Criteria:**
- Full JSON Schema validation (types, patterns, enums, min/max, nested objects)
- Uses `jsonschema` crate
- Validation errors are descriptive

---

### UX-4105: Implement Real Tool Execution

**Priority:** P1
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/tools/executor.rs`

**Description:**

Replace stubs with real implementations:

- `read_file` — read file content within workspace boundary
- `grep_search` — search for pattern in files using regex
- `list_dir` — list directory contents
- `apply_patch` — apply unified diff patch (requires approval)
- `run_command` — spawn process with timeout (requires approval)

All file operations enforce workspace boundary. All command operations enforce timeout.

**Acceptance Criteria:**
- `read_file` reads files within workspace
- `grep_search` searches with regex
- `list_dir` lists directory contents
- `apply_patch` applies patches (with approval)
- `run_command` runs commands with timeout (with approval)
- All operations enforce workspace boundary
- All operations enforce path safety (no `..` traversal)

---

### UX-4106: Add Streaming `tool_calls` Delta Support

**Priority:** P2
**Type:** Feature
**Files:**
- `crates/brainiak-gateway/src/openai/streaming.rs`
- `crates/brainiak-gateway/src/pipeline/mod.rs`

**Description:**

Support streaming tool calls where the provider streams JSON blobs for function arguments:

```rust
// In streaming chunk:
Delta {
    role: None,
    content: None,
    tool_calls: Some(vec![DeltaToolCall {
        index: 0,
        id: Some("call_abc".to_string()),
        function: Some(DeltaFunction { name: Some("read_file".to_string()), arguments: Some("{\"path\":".to_string()) }),
    }]),
}
```

**Acceptance Criteria:**
- Streaming `tool_calls` delta is supported
- Tool call arguments are accumulated across chunks
- When stream ends with `finish_reason: "tool_calls"`, the tool loop is triggered

---

## 4. Pipeline Step Mapping

| Step | Sprint 41 Status |
|------|:---:|
| 11. Select tool profile | ✅ **NEW** |
| 15. Execute tool loop | ✅ **NEW** |

**Sprint 41 wires 2 more steps — bringing total from 17 to 19 of 20.**

---

## 5. Acceptance Criteria

```
Tool profile is selected based on workspace and task type.
Multi-turn tool call loop is implemented and works.
Production ToolRegistry has 5+ tools registered.
Full JSON Schema validation works.
Real tool execution works (read_file, grep_search, list_dir, apply_patch, run_command).
Tool results are redacted before being sent back to provider.
Streaming tool_calls delta is supported.
All existing tests still pass.
Health check: 7/7 gates pass.
```
