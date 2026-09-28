//! The harness loop (S76-006 + S78-002/S78-003 integration points).
//!
//! One loop, two renderers (headless JSON / TUI), driven by
//! `HarnessEvent`s. The loop:
//!
//! 1. Optionally triages the task once per task (S78-002 — KV-cache guard:
//!    never re-triages mid-task).
//! 2. Builds the context via `ContextBuilder` with the resolved
//!    `CachePolicy` (S76-004).
//! 3. Calls the model (streaming when supported, S78-003).
//! 4. Executes tool calls through the `ToolProvider` (S76-001/002) with
//!    policy enforcement and `ToolMask` (S76-005).

use crate::cache_policy::{CacheLedger, CacheMode, CachePolicy};
use crate::context::{ContextBuilder, ContextMessage};
use crate::events::{HarnessEvent, TaskStatus, args_digest};
use crate::masking::{LoopPhase, MaskStrategy, ToolMask};
use crate::tool_provider::ToolProvider;
use brainiak_core::ModelProviderKind;
use brainiak_models::{ChatRequest, ChatResponse, ModelClient, ThinkingEffort, ThinkingRequest};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Triage classification (S78-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EffortClass {
    Simple,
    Medium,
    Complex,
    Max,
}

/// brainiak.json → harness (partial: thinking + cache knobs).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HarnessConfig {
    /// Triagem: `None` = skip triage entirely (single-model mode).
    /// `Some(model)` = triage with this model id.
    pub triage_model: Option<String>,
    /// Execution model id (what the loop sends as `model`). When None,
    /// falls back to the provider's default_model at request time.
    pub model: Option<String>,
    /// Fixed effort override (skips triage when set).
    pub fixed_effort: Option<ThinkingEffort>,
    /// Cache mode (auto | anthropic | prefix).
    pub cache_mode: CacheMode,
    /// Provider kind for cache/strategy detection.
    pub provider_kind: ModelProviderKind,
    /// Provider supports response prefilling?
    pub provider_prefills: bool,
    /// Streaming preference (uses stream_chat when the provider supports it).
    pub prefer_streaming: bool,
    /// Max loop steps.
    pub max_steps: u32,
    /// Session id (for event correlation).
    pub session_id: String,
    /// CoT fallback for non-thinking providers: auto | always | never.
    pub cot_fallback: CotFallback,
    /// Lifecycle hooks (audit F8: wire the S79-001 HookBus into the loop).
    pub hooks: crate::hooks::HooksConfig,
    /// Compaction config (audit F8: wire S77-005 into the loop).
    pub compaction: crate::compaction::CompactionConfig,
}

impl Default for HarnessConfig {
    fn default() -> Self {
        Self {
            triage_model: None,
            model: None,
            fixed_effort: None,
            cache_mode: CacheMode::Auto,
            provider_kind: ModelProviderKind::OpenAiCompatible,
            provider_prefills: false,
            prefer_streaming: true,
            max_steps: 25,
            session_id: uuid::Uuid::new_v4().to_string(),
            cot_fallback: CotFallback::Auto,
            hooks: crate::hooks::HooksConfig::default(),
            compaction: crate::compaction::CompactionConfig::default(),
        }
    }
}

/// brainiak.json → harness.thinking.cotFallback
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CotFallback {
    #[default]
    Auto,
    Always,
    Never,
}

/// Result of the loop.
pub struct HarnessResult {
    pub status: TaskStatus,
    pub summary: String,
    pub cache_ledger: CacheLedger,
    pub effort_class: Option<EffortClass>,
    pub total_usage: TokenTotals,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct TokenTotals {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub steps: u64,
}

/// Chain-of-thought instruction for non-thinking providers.
const COT_INSTRUCTION: &str = "Think through this step by step before answering or calling tools. Reason about the task, list the steps you will take, then act.";

pub struct HarnessLoop {
    provider: Arc<dyn ToolProvider>,
    model: Arc<dyn ModelClient>,
    config: HarnessConfig,
    event_tx: tokio::sync::mpsc::Sender<HarnessEvent>,
    cache_ledger: CacheLedger,
    mask: ToolMask,
    totals: TokenTotals,
    budgets: crate::budgets::BudgetTracker,
}

impl HarnessLoop {
    pub fn new(
        provider: Arc<dyn ToolProvider>,
        model: Arc<dyn ModelClient>,
        config: HarnessConfig,
        event_tx: tokio::sync::mpsc::Sender<HarnessEvent>,
    ) -> Self {
        let budgets = crate::budgets::BudgetTracker::new(
            crate::budgets::BudgetLimits::default(),
            config.session_id.clone(),
        );
        let mask = ToolMask::new(LoopPhase::Planning);
        Self {
            provider,
            model,
            config,
            event_tx,
            cache_ledger: CacheLedger::new(),
            mask,
            totals: TokenTotals::default(),
            budgets,
        }
    }

    /// Replace the runtime budget limits (tests and Autopilot callers).
    pub fn set_budget_limits(&mut self, limits: crate::budgets::BudgetLimits) {
        self.budgets = crate::budgets::BudgetTracker::new(limits, self.config.session_id.clone());
    }

    /// Activate the kill switch: every subsequent admission is denied.
    pub fn kill(&mut self) {
        self.budgets.kill();
    }

    /// Run one task to completion.
    pub async fn run(&mut self, task: &str) -> anyhow::Result<HarnessResult> {
        let mut hook_bus =
            crate::hooks::HookBus::new(self.config.hooks.clone(), self.config.session_id.clone());
        let _ = self
            .event_tx
            .send(HarnessEvent::TaskStarted {
                task: task.to_string(),
                session_id: self.config.session_id.clone(),
            })
            .await;

        // ── Triage (once per task — KV-cache guard) ────────────────────
        let effort_class = self.triage(task).await?;
        let effort: Option<ThinkingEffort> = match (&self.config.fixed_effort, &effort_class) {
            (Some(f), _) => Some(*f),
            (None, Some(c)) => Some(match c {
                EffortClass::Simple => ThinkingEffort::Low,
                EffortClass::Medium => ThinkingEffort::Medium,
                EffortClass::Complex | EffortClass::Max => ThinkingEffort::High,
            }),
            (None, None) => None,
        };

        // ── Context + cache policy ─────────────────────────────────────
        let tools = self.provider.tools();
        let mut ctx = ContextBuilder::with_default_sections();
        let policy = CachePolicy::resolve(self.config.cache_mode, &self.config.provider_kind);
        policy.apply(&mut ctx);
        ctx.set(
            crate::context::Section::Tools,
            crate::context::SectionContent::Tools(tools.clone()),
        );
        ctx.set(
            crate::context::Section::SystemPrompt,
            crate::context::SectionContent::Text(self.system_prompt(task, effort_class)),
        );
        ctx.push_message(ContextMessage {
            role: "user".into(),
            content: task.to_string(),
            tool_call_id: None,
            tool_calls_json: None,
        });

        let mut status = TaskStatus::Failed;
        let mut summary = String::new();

        for step in 0..self.config.max_steps {
            // S103-002: budget admission before every model step. Exhaustion
            // terminates with a structured event and recoverable state — the
            // loop never silently overruns tokens, cost, or wall-clock time.
            if let Err(error) = self.budgets.admit_step() {
                let event = self.budgets.terminal_event(&error);
                let _ = self
                    .event_tx
                    .send(crate::events::HarnessEvent::BudgetExhausted {
                        dimension: event.dimension.as_str().to_string(),
                        limit: event.limit,
                        observed: event.observed,
                    })
                    .await;
                summary = format!("budget exhausted: {}", event.dimension.as_str());
                status = TaskStatus::Cancelled;
                break;
            }
            // Mask directive for the current phase (deterministic text).
            let directive = match self.strategy() {
                MaskStrategy::Prompt => self.mask.prompt_directive(&tools),
                MaskStrategy::Prefilling => None, // prefill applied below
            };

            let messages = ctx.to_chat_messages(directive.as_deref());
            let request = ChatRequest {
                model: self.model_id(effort_class),
                messages,
                temperature: None,
                max_tokens: Some(4096),
                tools: Some(
                    tools
                        .iter()
                        .map(|t| brainiak_models::ToolSpec {
                            name: t.name.clone(),
                            description: t.description.clone(),
                            parameters: t.parameters.clone(),
                        })
                        .collect(),
                ),
                tool_choice: Some("auto".into()),
                response_format: None,
                stream: None,
            };
            let thinking_req = ThinkingRequest {
                base: request,
                effort,
            };

            // ── Model call: streaming when preferred ───────────────────
            let response = if self.config.prefer_streaming {
                let (tx, mut rx) = tokio::sync::mpsc::channel::<String>(64);
                let stream_fut = self.model.stream_chat(thinking_req.base.clone(), tx);
                tokio::pin!(stream_fut);

                let result: Option<ChatResponse>;
                let mut throttled = String::new();
                // Audit F7: throttle window — batch deltas every ~100ms
                // instead of one event per token (event spam floods the
                // JSON output and the TUI renderer).
                let mut window_start = tokio::time::Instant::now();
                loop {
                    tokio::select! {
                        r = &mut stream_fut => {
                            result = Some(r?);
                            break;
                        }
                        Some(delta) = rx.recv() => {
                            throttled.push_str(&delta);
                            if window_start.elapsed() >= tokio::time::Duration::from_millis(100) {
                                let batch = std::mem::take(&mut throttled);
                                let _ = self.event_tx.send(HarnessEvent::StreamDelta { text: batch }).await;
                                window_start = tokio::time::Instant::now();
                            }
                        }
                    }
                }
                if !throttled.is_empty() {
                    let _ = self
                        .event_tx
                        .send(HarnessEvent::StreamDelta { text: throttled })
                        .await;
                }
                result.unwrap_or_default()
            } else {
                self.model.chat_with_thinking(thinking_req).await?
            };

            // Record usage (S78-004 groundwork).
            let (p, c) = response
                .usage
                .as_ref()
                .map(|u| (u.prompt_tokens as u64, u.completion_tokens as u64))
                .unwrap_or((0, 0));
            self.totals.prompt_tokens += p;
            self.totals.completion_tokens += c;
            self.totals.steps += 1;
            self.budgets.record_tokens(p, c);
            let _ = self
                .event_tx
                .send(HarnessEvent::Usage {
                    prompt_tokens: p,
                    completion_tokens: c,
                    cache_read_tokens: 0,
                    cache_write_tokens: 0,
                })
                .await;

            // No tool calls → done.
            if response.tool_calls.is_empty() {
                summary = response.content.clone().unwrap_or_default();
                status = TaskStatus::Completed;
                break;
            }

            // Assistant turn with tool calls (OpenAI wire format echo).
            let tool_calls_value: serde_json::Value = response
                .tool_calls
                .iter()
                .map(|tc| {
                    serde_json::json!({
                        "id": tc.id,
                        "type": "function",
                        "function": { "name": tc.name, "arguments": tc.arguments }
                    })
                })
                .collect::<Vec<_>>()
                .into();
            ctx.push_message(ContextMessage {
                role: "assistant".into(),
                content: response.content.clone().unwrap_or_default(),
                tool_call_id: None,
                tool_calls_json: Some(tool_calls_value),
            });

            // Phase transition on first write tool (state machine demo;
            // real transitions evolve with S77-005 planning integration).
            if self.mask.phase() == LoopPhase::Planning {
                self.mask.transition(LoopPhase::Executing);
            }

            for tc in &response.tool_calls {
                // S103-002: tool-call budget admission. Exhaustion stops the
                // loop with a structured terminal event, never mid-dispatch.
                if let Err(error) = self.budgets.admit_tool_call() {
                    let event = self.budgets.terminal_event(&error);
                    let _ = self
                        .event_tx
                        .send(crate::events::HarnessEvent::BudgetExhausted {
                            dimension: event.dimension.as_str().to_string(),
                            limit: event.limit,
                            observed: event.observed,
                        })
                        .await;
                    summary = format!("budget exhausted: {}", event.dimension.as_str());
                    status = TaskStatus::Cancelled;
                    break;
                }
                self.budgets.record_tool_call();
                // Mask enforcement: masked tool → deterministic refusal.
                if !self.mask.is_allowed(&tc.name) {
                    let refusal = serde_json::json!({
                        "error": format!(
                            "tool '{}' is masked in the {} phase",
                            tc.name,
                            format!("{:?}", self.mask.phase()).to_lowercase()
                        )
                    });
                    ctx.push_message(ContextMessage {
                        role: "tool".into(),
                        content: refusal.to_string(),
                        tool_call_id: Some(tc.id.clone()),
                        tool_calls_json: None,
                    });
                    continue;
                }

                let args: serde_json::Value =
                    serde_json::from_str(&tc.arguments).unwrap_or(serde_json::Value::Null);
                let args_json = args.to_string();
                // Audit F8: before-tool hook (failure-isolated).
                let hook_outcome = hook_bus.on_before_tool(&tc.name, &args_json);
                if let crate::hooks::HookOutcome::Failed(reason) = &hook_outcome {
                    tracing::warn!(tool = %tc.name, reason, "on_before_tool hook failed (isolated)");
                }
                let _ = self
                    .event_tx
                    .send(HarnessEvent::ToolCallStarted {
                        tool: tc.name.clone(),
                        args_digest: args_digest(&args),
                    })
                    .await;

                let req = brainiak_core::ToolRequest {
                    workspace_id: "default".to_string(),
                    project_id: None,
                    tool: tc.name.clone(),
                    args: args.clone(),
                    request_id: uuid::Uuid::new_v4().to_string(),
                };

                let started = std::time::Instant::now();
                match self.provider.execute(req).await {
                    Ok(exec) => {
                        let ok = exec.response.ok;
                        let status_str = if ok { "success" } else { "error" };
                        let _ = self
                            .event_tx
                            .send(HarnessEvent::ToolCallFinished {
                                tool: tc.name.clone(),
                                status: status_str.to_string(),
                                duration_ms: exec.duration_ms,
                            })
                            .await;
                        let _ = hook_bus.on_after_tool(&tc.name, &args_json, status_str);
                        ctx.push_message(ContextMessage {
                            role: "tool".into(),
                            content: exec.response.output.to_string(),
                            tool_call_id: Some(tc.id.clone()),
                            tool_calls_json: None,
                        });
                    }
                    Err(e) => {
                        let _ = self
                            .event_tx
                            .send(HarnessEvent::ToolCallFinished {
                                tool: tc.name.clone(),
                                status: "error".to_string(),
                                duration_ms: started.elapsed().as_millis() as u64,
                            })
                            .await;
                        let _ = self
                            .event_tx
                            .send(HarnessEvent::Error {
                                message: e.to_string(),
                            })
                            .await;
                        let _ = hook_bus.on_after_tool(&tc.name, &args_json, "error");
                        let _ = hook_bus.on_error(&e.to_string());
                        ctx.push_message(ContextMessage {
                            role: "tool".into(),
                            content: serde_json::json!({ "error": e.to_string() }).to_string(),
                            tool_call_id: Some(tc.id.clone()),
                            tool_calls_json: None,
                        });
                    }
                }
            }

            // Audit F8: compaction check each step (budget-triggered,
            // failure/todo sections protected, S77-005).
            let compaction = self.config.compaction.clone();
            let model_ref: Option<&dyn ModelClient> = if compaction.enabled {
                Some(self.model.as_ref())
            } else {
                None
            };
            match crate::compaction::maybe_compact(&mut ctx, &compaction, model_ref, "default")
                .await
            {
                Ok(outcome) if outcome.performed => {
                    let _ = self
                        .event_tx
                        .send(HarnessEvent::CompactionApplied {
                            messages_compacted: outcome.messages_compacted,
                            tokens_saved: outcome.tokens_saved,
                        })
                        .await;
                }
                Ok(_) => {}
                Err(e) => {
                    tracing::warn!(error = %e, "compaction failed (isolated, loop continues)");
                }
            }
            let _ = step;
        }

        if status != TaskStatus::Completed {
            if summary.is_empty() {
                summary = format!("max_steps ({}) reached", self.config.max_steps);
            }
            status = TaskStatus::MaxStepsReached;
        }

        let _ = self
            .event_tx
            .send(HarnessEvent::TaskFinished {
                status,
                summary: summary.clone(),
            })
            .await;
        // Audit F8: task-complete hook.
        let _ = hook_bus.on_task_complete(&format!("{status:?}").to_lowercase());

        Ok(HarnessResult {
            status,
            summary,
            cache_ledger: std::mem::take(&mut self.cache_ledger),
            effort_class,
            total_usage: self.totals.clone(),
        })
    }

    fn strategy(&self) -> MaskStrategy {
        if self.config.provider_prefills {
            MaskStrategy::Prefilling
        } else {
            MaskStrategy::Prompt
        }
    }

    fn model_id(&self, _class: Option<EffortClass>) -> String {
        // Execution model: explicit config → provider default (resolved by
        // the OpenAI-compatible layer as empty string = provider default).
        self.config
            .model
            .clone()
            .or_else(|| self.config.triage_model.clone())
            .unwrap_or_else(|| "default".into())
    }

    fn system_prompt(&self, _task: &str, _class: Option<EffortClass>) -> String {
        let mut prompt = String::from(
            "You are the Brainiak harness agent. Use the available tools to complete the user's task. Call `finish`-style behavior by responding without tool calls when done.",
        );
        // CoT fallback for non-thinking providers (S78-001 degradation rule).
        let capability = brainiak_models::thinking_capability(&self.config.provider_kind);
        let needs_cot = match self.config.cot_fallback {
            CotFallback::Always => true,
            CotFallback::Never => false,
            CotFallback::Auto => capability == brainiak_models::ThinkingCapability::None,
        };
        if needs_cot {
            prompt.push_str("\n\n");
            prompt.push_str(COT_INSTRUCTION);
        }
        prompt
    }

    /// One triage call per task (S78-002). Returns None when triage is
    /// disabled (fixed effort or no triage model).
    async fn triage(&mut self, task: &str) -> anyhow::Result<Option<EffortClass>> {
        if self.config.fixed_effort.is_some() {
            return Ok(None);
        }
        let Some(model) = self.config.triage_model.clone() else {
            return Ok(None);
        };

        let rubric = "Classify the task complexity. Reply with ONLY minified JSON: \
{\"effort\":\"simple|medium|complex|max\",\"rationale\":\"...\"} \
simple: single-tool lookup or trivial answer; medium: multi-step edit; \
complex: multi-file refactor with tests; max: architecture-level work.";
        let request = ChatRequest {
            model,
            messages: vec![
                brainiak_models::ChatMessage {
                    role: "system".into(),
                    content: rubric.into(),
                    tool_call_id: None,
                    tool_calls: None,
                },
                brainiak_models::ChatMessage {
                    role: "user".into(),
                    content: task.into(),
                    tool_call_id: None,
                    tool_calls: None,
                },
            ],
            temperature: Some(0.0),
            max_tokens: Some(200),
            tools: None,
            tool_choice: None,
            response_format: None,
            stream: None,
        };

        // Defensive parse: invalid JSON → medium (documented default).
        let class = match self.model.chat(request).await {
            Ok(resp) => resp
                .content
                .as_deref()
                .and_then(extract_json)
                .and_then(|v: serde_json::Value| {
                    serde_json::from_value::<EffortClass>(v["effort"].clone()).ok()
                })
                .unwrap_or(EffortClass::Medium),
            Err(_) => EffortClass::Medium,
        };

        // B-1 fix: emit the EffortClass itself, not None. The effort_mix
        // metric (metrics.rs) matches on "simple"/"medium"/"complex"/"max" —
        // emitting ThinkingEffort would collapse Complex|Max into "high" and
        // lose the router's distinction. Provenance: which model did triage.
        let wire = match class {
            EffortClass::Simple => "simple",
            EffortClass::Medium => "medium",
            EffortClass::Complex => "complex",
            EffortClass::Max => "max",
        };

        let _ = self
            .event_tx
            .send(HarnessEvent::Thinking {
                effort: Some(wire.to_owned()),
                model: self.config.triage_model.clone(),
                rationale: Some(format!("{class:?}")),
                content_digest: None,
            })
            .await;
        Ok(Some(class))
    }
}

/// Extract the first JSON object from a model response.
fn extract_json(text: &str) -> Option<serde_json::Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end < start {
        return None;
    }
    serde_json::from_str(&text[start..=end]).ok()
}
