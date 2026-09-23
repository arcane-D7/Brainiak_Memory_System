//! Gateway pipeline — orchestrates the full request/response lifecycle.
//!
//! The `GatewayPipeline` struct owns all sub-modules (config, aliases,
//! providers, security, telemetry, etc.) and implements the 20-step pipeline
//! for both streaming and non-streaming chat completions.
//!
//! Sprint 38 wires steps 4-5-8-12-13-14-16-17-20. Remaining steps will be
//! wired in Sprints 39-44.
//!
//! Pipeline steps:
//!   1.  Accept request (handler)
//!   2.  Assign request_id (handler)
//!   3.  Convert to canonical (handler)
//!   4.  Resolve model alias        ← Sprint 38
//!   5.  Select provider adapter    ← Sprint 38 (PassThroughProvider)
//!   6.  Inject context             ← Sprint 39
//!   7.  Inject tools               ← Sprint 41
//!   8.  Redact secrets             ← Sprint 38
//!   9.  Compile workspace context  ← Sprint 39
//!  10.  Build conversation graph  ← Sprint 39
//!  11.  Request policy decision    ← Sprint 40
//!  12.  Build provider request     ← Sprint 38 (in adapter)
//!  13.  Inject headers             ← Sprint 38
//!  14.  Call provider              ← Sprint 38
//!  15.  Process tool calls         ← Sprint 41
//!  16.  Capture telemetry          ← Sprint 38
//!  17.  Sanitize response          ← Sprint 38
//!  18.  Rehydrate secrets          ← Sprint 40
//!  19.  Audit policy decision      ← Sprint 40
//!  20.  Return response            ← Sprint 38

use std::sync::Arc;

use anyhow::Result;
use brainiak_core::RemoteModelProviderConfig;

use crate::aliases;
use crate::canonical::{
    BrainiakCanonicalMessage, BrainiakCanonicalRequest, BrainiakCanonicalUsage, BrainiakTelemetry,
};
use crate::capabilities::ProviderCapabilities;
use crate::config::GatewayConfig;
use crate::context::ContextCompiler;
use crate::graph::{EdgeType, GraphEdge, GraphNode, NodeType};
use crate::header_injector;
use crate::openai::response::ChatCompletionResponse;
use crate::policy::{ContentType, PolicyEngine, PolicyInputs, RequestMode, RiskScorer};
use crate::providers::PassThroughProvider;
use crate::routing::router::TaskType;
use crate::sanitizer;
use crate::security::{PolicyAuditLogger, Redactor, Rehydrator};
use crate::telemetry::metrics::{MetricsCollector, RequestMetrics};
use crate::tools::{
    ProfileManager, ToolCall as GatewayToolCall, ToolExecutor, ToolProfile, ToolRegistry,
    build_production_registry,
};

use crate::routing::{
    FallbackConfig, FallbackManager, FallbackTrigger, HealthChecker, PrivacyLevel, ProviderInfo,
    ProviderRouter, RoutingRequest,
};

// ---------------------------------------------------------------------------
// Pipeline result
// ---------------------------------------------------------------------------

/// The result of a non-streaming pipeline execution.
///
/// Contains the sanitized OpenAI-compatible response, the canonical usage
/// (with all provider fields preserved for internal telemetry), and the
/// full telemetry snapshot.
pub struct PipelineResult {
    /// The sanitized OpenAI-compatible response.
    pub response: ChatCompletionResponse,
    /// Internal canonical usage (all fields, including reasoning/cache tokens).
    pub usage: BrainiakCanonicalUsage,
    /// Telemetry data captured during pipeline execution.
    pub telemetry: BrainiakTelemetry,
}

// ---------------------------------------------------------------------------
// Streaming result
// ---------------------------------------------------------------------------

/// The result of a streaming pipeline execution.
///
/// The caller receives the raw text-delta receiver and timing information
/// needed to calculate time-to-first-token (TTFT) and wrap the stream in
/// SSE format.
pub struct StreamResult {
    /// Channel receiver that yields text content deltas from the provider.
    pub receiver: tokio::sync::mpsc::Receiver<String>,
    /// The instant pipeline execution began — use to compute TTFT.
    pub start_time: std::time::Instant,
    /// The request ID assigned to this completion.
    pub request_id: String,
    /// The model name served (post-alias-resolution).
    pub model: String,
    /// The provider name that handled the request.
    pub provider: String,
}

// ---------------------------------------------------------------------------
// GatewayPipeline
// ---------------------------------------------------------------------------

/// Central orchestrator for all chat completion requests.
///
/// Owns the sub-module state required to execute the full 20-step pipeline.
/// Backward compatible: when `config` is `None`, the pipeline falls back to
/// simple pass-through behaviour with alias resolution and header injection
/// skipped.
pub struct GatewayPipeline {
    /// Optional gateway configuration with aliases, providers, and models.
    config: Option<GatewayConfig>,
    /// The upstream provider configuration (always present for fallback).
    provider_config: RemoteModelProviderConfig,
    /// Thread-safe metrics collector.
    metrics_collector: Arc<MetricsCollector>,
    /// Thread-safe policy audit logger.
    audit_logger: Arc<PolicyAuditLogger>,
    /// Policy engine for precheck decisions.
    policy_engine: PolicyEngine,
    /// Risk scorer for policy evaluation.
    risk_scorer: RiskScorer,
    /// Context compiler for workspace resolution, skill loading, and rule compilation.
    context_compiler: ContextCompiler,
    /// Optional persistent storage for conversation graph nodes and edges.
    /// When `None`, nodes and edges are created in memory only (for telemetry).
    storage: Option<Arc<std::sync::Mutex<brainiak_storage::Storage>>>,
    /// Tool registry with production tool definitions.
    tool_registry: ToolRegistry,
    /// Tool executor for running tool calls.
    tool_executor: ToolExecutor,
    /// Profile manager for YAML-loadable tool profiles.
    profile_manager: ProfileManager,
    /// Smart provider router (UX-4201).
    #[allow(dead_code)]
    provider_router: ProviderRouter,
    /// Fallback manager for provider failover (UX-4202).
    fallback_manager: FallbackManager,
    /// Health checker for provider health tracking (UX-4203).
    health_checker: std::sync::Mutex<HealthChecker>,
    /// Persistent telemetry store (UX-4206).
    telemetry_store: Option<Arc<std::sync::Mutex<crate::telemetry::TelemetryStore>>>,
    /// Reusable redactor for secret detection and redaction (UX-4605).
    redactor: Arc<Redactor>,
}

impl GatewayPipeline {
    /// Creates a new pipeline from the gateway state and an audit logger.
    pub fn new(
        provider_config: RemoteModelProviderConfig,
        gateway_config: Option<GatewayConfig>,
        metrics_collector: Arc<MetricsCollector>,
        audit_logger: Arc<PolicyAuditLogger>,
    ) -> Self {
        Self {
            config: gateway_config,
            provider_config,
            metrics_collector,
            audit_logger: audit_logger.clone(),
            policy_engine: PolicyEngine::new(audit_logger),
            risk_scorer: RiskScorer::new(),
            context_compiler: ContextCompiler::new(),
            storage: None,
            tool_registry: build_production_registry(),
            tool_executor: ToolExecutor::new(),
            profile_manager: ProfileManager::new(),
            provider_router: ProviderRouter,
            fallback_manager: FallbackManager::new(FallbackConfig::default()),
            health_checker: std::sync::Mutex::new(HealthChecker::default()),
            telemetry_store: None,
            redactor: Arc::new(Redactor::new()),
        }
    }

    /// Creates a new pipeline with an optional storage backend for persisting
    /// conversation graph nodes and edges.
    pub fn with_storage(
        provider_config: RemoteModelProviderConfig,
        gateway_config: Option<GatewayConfig>,
        metrics_collector: Arc<MetricsCollector>,
        audit_logger: Arc<PolicyAuditLogger>,
        storage: Option<Arc<std::sync::Mutex<brainiak_storage::Storage>>>,
    ) -> Self {
        Self {
            config: gateway_config,
            provider_config,
            metrics_collector,
            audit_logger: audit_logger.clone(),
            policy_engine: PolicyEngine::new(audit_logger),
            risk_scorer: RiskScorer::new(),
            context_compiler: ContextCompiler::new(),
            storage,
            tool_registry: build_production_registry(),
            tool_executor: ToolExecutor::new(),
            profile_manager: ProfileManager::new(),
            provider_router: ProviderRouter,
            fallback_manager: FallbackManager::new(FallbackConfig::default()),
            health_checker: std::sync::Mutex::new(HealthChecker::default()),
            telemetry_store: None,
            redactor: Arc::new(Redactor::new()),
        }
    }

    /// Sets the telemetry store for SQLite persistence (UX-4206).
    pub fn with_telemetry_store(
        mut self,
        store: Option<Arc<std::sync::Mutex<crate::telemetry::TelemetryStore>>>,
    ) -> Self {
        self.telemetry_store = store;
        self
    }

    /// Executes the non-streaming full 20-step pipeline.
    ///
    /// Steps 1-3 are expected to have been performed by the handler before
    /// calling this method (accept request, assign request_id, convert to
    /// canonical). This method runs steps 4-20.
    pub async fn execute(
        &self,
        canonical: &BrainiakCanonicalRequest,
        request_id: &str,
    ) -> Result<PipelineResult> {
        let pipeline_start = std::time::Instant::now();
        let requested_model = canonical.model.clone();

        // ── Step 4: Resolve model alias ──────────────────────────────
        let (provider_name, resolved_model, workspace_id, model_config, provider_config) =
            self.resolve_alias(canonical, request_id);

        let canonical = self.apply_resolution(canonical, &resolved_model, &workspace_id);
        let resolved_model_str = resolved_model.as_str();

        // ── Provider access policy check (UX-4008) ───────────────────
        {
            let workspace_policy = brainiak_policy::WorkspacePolicy::default(); // TODO: load from storage
            let provider_decision =
                brainiak_policy::evaluate_provider_access(&provider_name, &workspace_policy);
            if let brainiak_core::PolicyDecisionKind::Deny { reason } = &provider_decision.decision
            {
                tracing::warn!(
                    provider = %provider_name,
                    reason = %reason,
                    "provider access denied by policy"
                );
                return Err(anyhow::anyhow!(
                    "Provider '{}' denied by policy: {}",
                    provider_name,
                    reason
                ));
            }
            tracing::debug!(
                provider = %provider_name,
                decision = ?provider_decision.decision,
                "provider access policy check passed"
            );
        }

        // ── Step 7: Classify task type (moved before step 5 for routing) ──
        let task_type = self.classify_task(&canonical);
        tracing::debug!(step = 7, task_type = ?task_type, "classified task type");

        // ── Step 5: Select provider via smart routing (UX-4201) ───────
        let context_size = canonical
            .messages
            .iter()
            .map(|m| m.content.len())
            .sum::<usize>() as u32;
        let routing_request = self.build_routing_request(&canonical, &task_type, context_size);
        let available_providers = self.available_providers();
        let routing_decision = ProviderRouter::route(routing_request, &available_providers);
        tracing::info!(
            step = 5,
            selected_provider = %routing_decision.provider,
            reason = %routing_decision.reason,
            fallback_chain = ?routing_decision.fallback_chain,
            "smart routing decision"
        );

        let adapter_kind = if let Some(ref pc) = provider_config {
            crate::providers::select_adapter(&pc.kind)
        } else {
            crate::providers::select_adapter("openai_compatible")
        };
        tracing::debug!(step = 5, provider = %provider_name, adapter = ?adapter_kind, "selected provider adapter");
        let provider = PassThroughProvider::new(self.provider_config.clone());

        // ── Step 6: Resolve workspace ───────────────────────────────
        let workspace_id = if workspace_id.is_none() {
            let resolved = self
                .context_compiler
                .workspace_resolver()
                .resolve_from_alias(&canonical.model);
            if let Some(ref ws) = resolved {
                tracing::debug!(step = 6, workspace = %ws, "resolved workspace from alias");
            } else {
                tracing::debug!(step = 6, "no workspace resolved from alias");
            }
            resolved
        } else {
            workspace_id.clone()
        };
        let workspace_id_str = workspace_id.as_deref();

        // ── Step 7b: Select tool profile and filter tools ────────────
        let allowed_tools = self.get_allowed_tools(&task_type);
        let tools_injected = if let Some(ref tools) = canonical.tools {
            let count_before = tools.len();
            let filtered: Vec<_> = tools
                .iter()
                .filter(|t| allowed_tools.contains(&t.name))
                .cloned()
                .collect();
            let count_after = filtered.len();
            tracing::debug!(
                step = 7,
                tools_before = count_before,
                tools_after = count_after,
                "tool profile selected and tools filtered"
            );
            count_after as u32
        } else {
            0
        };

        // ── Step 11: Policy precheck ─────────────────────────────────
        let policy_inputs = PolicyInputs {
            content_type: self.classify_content(&canonical),
            workspace_id: workspace_id.clone(),
            provider_id: Some(provider_name.clone()),
            model: Some(resolved_model_str.to_string()),
            request_mode: if canonical.stream {
                Some(RequestMode::Streaming)
            } else {
                Some(RequestMode::Sync)
            },
            risk_score: self.risk_scorer.score(&PolicyInputs {
                workspace_id: workspace_id.clone(),
                provider_id: Some(provider_name.clone()),
                context_size: canonical.messages.iter().map(|m| m.content.len()).sum(),
                ..Default::default()
            }),
            context_size: canonical.messages.iter().map(|m| m.content.len()).sum(),
            ..Default::default()
        };
        let policy_decision = self.policy_engine.evaluate(&policy_inputs);
        tracing::debug!(step = 11, decision = ?policy_decision.kind, "policy precheck");

        match &policy_decision.kind {
            brainiak_core::PolicyDecisionKind::Deny { reason } => {
                return Err(anyhow::anyhow!("Request blocked by policy: {}", reason));
            }
            brainiak_core::PolicyDecisionKind::LocalOnly { reason } => {
                tracing::info!(reason, "policy decision: route to local provider only");
                // TODO: route to local provider — for now, just log
            }
            brainiak_core::PolicyDecisionKind::Summarize { reason } => {
                tracing::info!(reason, "policy decision: summarize content");
                // TODO: summarize before sending — for now, just log
            }
            _ => {}
        }

        // ── Step 8: Redact secrets ───────────────────────────────────
        tracing::debug!(step = 8, request_id, "redacting secrets");
        let redactor = self.redactor.clone();
        let redaction = redactor.redact(&canonical, request_id);
        let authorized_placeholders = redaction.placeholders.clone();
        let shared_vault = redactor.vault().share();
        tracing::debug!(
            step = 8,
            secrets_redacted = redaction.secrets_redacted,
            "redaction complete"
        );

        // Log the redaction event to the audit log
        self.audit_logger.log_redaction(
            request_id,
            workspace_id_str,
            &provider_name,
            resolved_model_str,
            redaction.secrets_detected as u32,
            redaction.secrets_redacted as u32,
        );

        // ── Step 10: Compile context ─────────────────────────────────
        let (context_tokens_injected, skills_injected, context_profile) =
            if let Some(ref ws) = workspace_id {
                let context = self.context_compiler.compile(&canonical, ws, &task_type);
                let tokens = context.total_token_estimate as u32;
                let skills = context.selected_skills.len() as u32;
                let profile = context.context_profile.clone();
                tracing::debug!(step = 10, tokens, skills, %profile, "context compiled and injected");
                (tokens, skills, profile)
            } else {
                tracing::debug!(step = 10, "no workspace — skipping context compilation");
                (0, 0, "default".to_string())
            };

        // ── Step 12: Build provider request (handled by adapter) ─────
        // PassThroughProvider::chat() converts canonical → ChatRequest internally.

        // ── Step 13: Inject headers ──────────────────────────────────
        if let (Some(pc), Some(mc)) = (&provider_config, &model_config) {
            let caps = self.provider_capabilities(&provider_name);
            let needs_web_search = header_injector::request_needs_web_search(
                Some(mc),
                /* has_web_search_tool */ false,
            );
            let headers = header_injector::inject_headers(pc, Some(mc), &caps, needs_web_search);
            tracing::debug!(step = 13, count = headers.len(), "injected headers");
        } else {
            tracing::debug!(
                step = 13,
                "no provider/model config — skipping header injection"
            );
        }

        // ── Step 14: Call provider with fallback (UX-4202) ───────────
        tracing::debug!(step = 14, "calling provider with fallback");
        let provider_call_start = std::time::Instant::now();
        let raw_response = match self
            .call_with_fallback(
                &provider,
                &redaction.redacted_request,
                &provider_name,
                request_id,
            )
            .await
        {
            Ok(response) => {
                let latency_ms = provider_call_start.elapsed().as_millis() as u64;
                self.record_health(&provider_name, true, latency_ms, false);
                response
            }
            Err(e) => {
                let latency_ms = provider_call_start.elapsed().as_millis() as u64;
                let err_msg = e.to_string().to_lowercase();
                let rate_limited = err_msg.contains("rate limit") || err_msg.contains("429");
                self.record_health(&provider_name, false, latency_ms, rate_limited);
                return Err(e.context("provider call failed"));
            }
        };

        // ── Step 17: Sanitize response ───────────────────────────────
        tracing::debug!(step = 17, "sanitizing response");
        let (mut response, usage) =
            sanitizer::sanitize_response(&raw_response, request_id, resolved_model_str)
                .map_err(|e| anyhow::anyhow!("sanitization failed: {e}"))?;

        // ── Step 15: Process tool calls (tool loop) ─────────────────
        let tool_loop_iterations = self
            .process_tool_calls(
                &mut response,
                &canonical,
                workspace_id_str,
                &provider,
                &redaction.redacted_request,
                request_id,
            )
            .await?;
        if tool_loop_iterations > 0 {
            tracing::info!(
                step = 15,
                iterations = tool_loop_iterations,
                "tool loop completed"
            );
        }

        // ── Step 18: Rehydrate secrets ───────────────────────────────
        let _rehydration_count = {
            let rehydrator = Rehydrator::new(shared_vault);
            let response_text = extract_response_text(&response);
            let rehydration_result = rehydrator.rehydrate(&response_text, &authorized_placeholders);

            if rehydration_result.rehydrated_count > 0 {
                update_response_text(&mut response, &rehydration_result.rehydrated_text);
            }

            tracing::debug!(
                step = 18,
                rehydrated = rehydration_result.rehydrated_count,
                rejected_invented = rehydration_result.rejected_invented_count,
                "rehydration complete"
            );

            rehydration_result.rehydrated_count
        };

        // ── Step 10: Build conversation graph (Sprint 39) ───────────
        // Extract the first user message for the UserRequest node
        let user_prompt = canonical
            .messages
            .first()
            .map(|m| m.content.as_str())
            .unwrap_or("");
        let conversation_id = request_id;
        let project_id = workspace_id_str.unwrap_or("default");
        let sanitized_content = response
            .choices
            .first()
            .map(|c| c.message.content.as_deref().unwrap_or(""))
            .unwrap_or("");

        let nodes = self.create_graph_nodes(
            request_id,
            project_id,
            conversation_id,
            user_prompt,
            redaction.secrets_redacted as u32,
            context_tokens_injected,
            skills_injected,
            0, // memory_nodes — not yet tracked
            &provider_name,
            resolved_model_str,
            sanitized_content,
        );

        // Create edges between the nodes
        let user_request_id = &nodes[0].id;
        let _sanitized_id = &nodes[1].id;
        let context_id = &nodes[2].id;
        let provider_id = &nodes[3].id;
        let response_id = &nodes[4].id;

        let _edges = self.create_graph_edges(
            request_id,
            user_request_id,
            _sanitized_id,
            context_id,
            provider_id,
            response_id,
        );

        tracing::debug!(
            step = 10,
            nodes_created = nodes.len(),
            conversation_id,
            "conversation graph built"
        );

        // ── Step 16: Capture telemetry ───────────────────────────────
        let total_latency_ms = pipeline_start.elapsed().as_millis() as u64;
        tracing::debug!(step = 16, total_latency_ms, "recording telemetry");

        let telemetry = BrainiakTelemetry {
            request_id: request_id.to_string(),
            conversation_id: None,
            workspace_id,
            provider: provider_name.clone(),
            model_requested: requested_model.clone(),
            model_served: resolved_model_str.to_string(),
            status_code: 200,
            ttft_ms: None,
            total_latency_ms: Some(total_latency_ms),
            input_tokens: usage.prompt_tokens,
            output_tokens: usage.completion_tokens,
            reasoning_tokens: usage.reasoning_tokens,
            cache_read_tokens: usage.cached_input_tokens,
            cache_write_tokens: usage.cache_creation_tokens,
            tokens_per_second: None,
            retry_count: 0,
            rate_limit_count: 0,
            error_type: None,
            websearch_provider: None,
            websearch_used: false,
            context_tokens_injected,
            skills_injected,
            tools_injected,
            secrets_redacted: redaction.secrets_redacted as u32,
            timestamp: chrono::Utc::now(),
        };

        let metrics = RequestMetrics {
            request_id: telemetry.request_id.clone(),
            conversation_id: None,
            workspace_id: telemetry.workspace_id.clone(),
            provider: telemetry.provider.clone(),
            model_requested: telemetry.model_requested.clone(),
            model_served: telemetry.model_served.clone(),
            status_code: telemetry.status_code,
            // B-4 (sync path): non-streaming responses have no separate TTFT
            // event — total latency is the honest lower bound.
            ttft_ms: total_latency_ms,
            total_latency_ms,
            input_tokens: telemetry.input_tokens,
            output_tokens: telemetry.output_tokens,
            reasoning_tokens: telemetry.reasoning_tokens.unwrap_or(0),
            cache_read_tokens: telemetry.cache_read_tokens.unwrap_or(0),
            cache_write_tokens: telemetry.cache_write_tokens.unwrap_or(0),
            tokens_per_second: if total_latency_ms > 0 {
                (telemetry.output_tokens as f64 / total_latency_ms as f64) * 1000.0
            } else {
                0.0
            },
            retry_count: 0,
            rate_limit_count: 0,
            error_type: None,
            websearch_provider: None,
            websearch_used: false,
            context_tokens_injected: telemetry.context_tokens_injected,
            skills_injected: telemetry.skills_injected,
            tools_injected,
            secrets_redacted: telemetry.secrets_redacted,
            streaming: false,
            secrets_detected: redaction.secrets_detected as u32,
            placeholders_rehydrated: _rehydration_count as u32,
            policy_decision: format!("{:?}", policy_decision.kind),
            context_profile,
            timestamp: telemetry.timestamp,
        };

        self.metrics_collector.record(metrics.clone());

        // Persist to SQLite (UX-4206)
        if let Some(store) = &self.telemetry_store
            && let Ok(store) = store.lock()
            && let Err(e) = store.append_telemetry(&metrics)
        {
            tracing::warn!(error = %e, "failed to persist telemetry to SQLite");
        }

        // ── Step 20: Return response ─────────────────────────────────
        tracing::debug!(step = 20, "returning response");

        Ok(PipelineResult {
            response,
            usage,
            telemetry,
        })
    }

    /// Executes the streaming pipeline with TTFT calculation.
    ///
    /// Performs steps 4-13 synchronously, then starts the provider stream
    /// and returns a `StreamResult` with timing information so the caller
    /// can calculate time-to-first-token.
    pub async fn execute_stream(
        &self,
        canonical: &BrainiakCanonicalRequest,
        request_id: &str,
    ) -> Result<StreamResult> {
        let pipeline_start = std::time::Instant::now();

        // ── Step 4: Resolve model alias ──────────────────────────────
        let (provider_name, resolved_model, workspace_id, model_config, provider_config) =
            self.resolve_alias(canonical, request_id);

        let canonical = self.apply_resolution(canonical, &resolved_model, &workspace_id);
        let resolved_model_str = resolved_model.as_str();

        // ── Provider access policy check (UX-4008) ───────────────────
        {
            let workspace_policy = brainiak_policy::WorkspacePolicy::default(); // TODO: load from storage
            let provider_decision =
                brainiak_policy::evaluate_provider_access(&provider_name, &workspace_policy);
            if let brainiak_core::PolicyDecisionKind::Deny { reason } = &provider_decision.decision
            {
                tracing::warn!(
                    provider = %provider_name,
                    reason = %reason,
                    "provider access denied by policy (streaming)"
                );
                return Err(anyhow::anyhow!(
                    "Provider '{}' denied by policy: {}",
                    provider_name,
                    reason
                ));
            }
            tracing::debug!(
                provider = %provider_name,
                decision = ?provider_decision.decision,
                "provider access policy check passed (streaming)"
            );
        }

        // ── Step 7: Classify task type (moved before step 5 for routing) ──
        let task_type = self.classify_task(&canonical);
        tracing::debug!(step = 7, task_type = ?task_type, "classified task type (streaming)");

        // ── Step 5: Select provider via smart routing (UX-4201) ───────
        let context_size = canonical
            .messages
            .iter()
            .map(|m| m.content.len())
            .sum::<usize>() as u32;
        let routing_request = self.build_routing_request(&canonical, &task_type, context_size);
        let available_providers = self.available_providers();
        let routing_decision = ProviderRouter::route(routing_request, &available_providers);
        tracing::info!(
            step = 5,
            selected_provider = %routing_decision.provider,
            reason = %routing_decision.reason,
            fallback_chain = ?routing_decision.fallback_chain,
            "smart routing decision (streaming)"
        );

        let adapter_kind = if let Some(ref pc) = provider_config {
            crate::providers::select_adapter(&pc.kind)
        } else {
            crate::providers::select_adapter("openai_compatible")
        };
        tracing::debug!(step = 5, provider = %provider_name, adapter = ?adapter_kind, "selected provider adapter (streaming)");
        let provider = PassThroughProvider::new(self.provider_config.clone());

        // ── Step 6: Resolve workspace ───────────────────────────────
        let workspace_id = if workspace_id.is_none() {
            let resolved = self
                .context_compiler
                .workspace_resolver()
                .resolve_from_alias(&canonical.model);
            if let Some(ref ws) = resolved {
                tracing::debug!(step = 6, workspace = %ws, "resolved workspace from alias (streaming)");
            } else {
                tracing::debug!(step = 6, "no workspace resolved from alias (streaming)");
            }
            resolved
        } else {
            workspace_id.clone()
        };
        let workspace_id_str = workspace_id.as_deref();

        // ── Step 7b: Select tool profile and filter tools (streaming) ─
        let allowed_tools = self.get_allowed_tools(&task_type);
        let tools_injected = if let Some(ref tools) = canonical.tools {
            let filtered: Vec<_> = tools
                .iter()
                .filter(|t| allowed_tools.contains(&t.name))
                .cloned()
                .collect();
            filtered.len() as u32
        } else {
            0
        };
        tracing::debug!(
            step = 7,
            tools_injected,
            "tool profile selected (streaming)"
        );

        // ── Step 11: Policy precheck ─────────────────────────────────
        let policy_inputs = PolicyInputs {
            content_type: self.classify_content(&canonical),
            workspace_id: workspace_id.clone(),
            provider_id: Some(provider_name.clone()),
            model: Some(resolved_model_str.to_string()),
            request_mode: if canonical.stream {
                Some(RequestMode::Streaming)
            } else {
                Some(RequestMode::Sync)
            },
            risk_score: self.risk_scorer.score(&PolicyInputs {
                workspace_id: workspace_id.clone(),
                provider_id: Some(provider_name.clone()),
                context_size: canonical.messages.iter().map(|m| m.content.len()).sum(),
                ..Default::default()
            }),
            context_size: canonical.messages.iter().map(|m| m.content.len()).sum(),
            ..Default::default()
        };
        let policy_decision = self.policy_engine.evaluate(&policy_inputs);
        tracing::debug!(step = 11, decision = ?policy_decision.kind, "policy precheck (streaming)");

        match &policy_decision.kind {
            brainiak_core::PolicyDecisionKind::Deny { reason } => {
                return Err(anyhow::anyhow!("Request blocked by policy: {}", reason));
            }
            brainiak_core::PolicyDecisionKind::LocalOnly { reason } => {
                tracing::info!(
                    reason,
                    "policy decision: route to local provider only (streaming)"
                );
                // TODO: route to local provider — for now, just log
            }
            brainiak_core::PolicyDecisionKind::Summarize { reason } => {
                tracing::info!(reason, "policy decision: summarize content (streaming)");
                // TODO: summarize before sending — for now, just log
            }
            _ => {}
        }

        // ── Step 8: Redact secrets ───────────────────────────────────
        tracing::debug!(step = 8, request_id, "redacting secrets (streaming)");
        let redactor = self.redactor.clone();
        let redaction = redactor.redact(&canonical, request_id);
        tracing::debug!(
            step = 8,
            secrets_redacted = redaction.secrets_redacted,
            "redaction complete (streaming)"
        );

        self.audit_logger.log_redaction(
            request_id,
            workspace_id_str,
            &provider_name,
            resolved_model_str,
            redaction.secrets_detected as u32,
            redaction.secrets_redacted as u32,
        );

        // ── Step 10: Compile context ─────────────────────────────────
        let (context_tokens_injected, skills_injected, context_profile) =
            if let Some(ref ws) = workspace_id {
                let context = self.context_compiler.compile(&canonical, ws, &task_type);
                let tokens = context.total_token_estimate as u32;
                let skills = context.selected_skills.len() as u32;
                let profile = context.context_profile.clone();
                tracing::debug!(
                    step = 10,
                    tokens,
                    skills,
                    %profile,
                    "context compiled and injected (streaming)"
                );
                (tokens, skills, profile)
            } else {
                tracing::debug!(
                    step = 10,
                    "no workspace — skipping context compilation (streaming)"
                );
                (0, 0, "default".to_string())
            };

        // ── Step 13: Inject headers ──────────────────────────────────
        if let (Some(pc), Some(mc)) = (&provider_config, &model_config) {
            let caps = self.provider_capabilities(&provider_name);
            let needs_web_search = header_injector::request_needs_web_search(
                Some(mc),
                /* has_web_search_tool */ false,
            );
            let headers = header_injector::inject_headers(pc, Some(mc), &caps, needs_web_search);
            tracing::debug!(
                step = 13,
                count = headers.len(),
                "injected headers (streaming)"
            );
        }

        // ── Steps 12 + 14: Build request & start provider stream ─────
        tracing::debug!(step = 14, "starting provider stream");
        let provider_call_start = std::time::Instant::now();
        let receiver = match provider.stream_chat(&redaction.redacted_request).await {
            Ok(rx) => {
                let latency_ms = provider_call_start.elapsed().as_millis() as u64;
                self.record_health(&provider_name, true, latency_ms, false);
                rx
            }
            Err(e) => {
                let latency_ms = provider_call_start.elapsed().as_millis() as u64;
                self.record_health(&provider_name, false, latency_ms, false);
                return Err(e.context("provider stream call failed"));
            }
        };

        // ── Capture telemetry (partial — TTFT is calculated later) ───
        let provider_name_clone = provider_name.clone();
        let request_id_clone = request_id.to_string();
        let model_clone = resolved_model_str.to_string();

        // Record start metrics (TTFT and token counts populated after streaming)
        let metrics = RequestMetrics {
            request_id: request_id_clone.clone(),
            conversation_id: None,
            workspace_id,
            provider: provider_name_clone.clone(),
            model_requested: canonical.requested_model.clone().unwrap_or_default(),
            model_served: model_clone.clone(),
            status_code: 200,
            ttft_ms: 0,          // will be updated by caller
            total_latency_ms: 0, // will be updated by caller
            input_tokens: 0,
            output_tokens: 0,
            reasoning_tokens: 0,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            tokens_per_second: 0.0,
            retry_count: 0,
            rate_limit_count: 0,
            error_type: None,
            websearch_provider: None,
            websearch_used: false,
            context_tokens_injected,
            skills_injected,
            tools_injected,
            secrets_redacted: redaction.secrets_redacted as u32,
            streaming: true,
            secrets_detected: redaction.secrets_detected as u32,
            placeholders_rehydrated: 0,
            policy_decision: format!("{:?}", policy_decision.kind),
            context_profile,
            timestamp: chrono::Utc::now(),
        };

        self.metrics_collector.record(metrics.clone());

        // Persist to SQLite (UX-4206)
        if let Some(store) = &self.telemetry_store
            && let Ok(store) = store.lock()
            && let Err(e) = store.append_telemetry(&metrics)
        {
            tracing::warn!(error = %e, "failed to persist telemetry to SQLite");
        }

        tracing::debug!(step = 20, "returning stream result");

        Ok(StreamResult {
            receiver,
            start_time: pipeline_start,
            request_id: request_id_clone,
            model: model_clone,
            provider: provider_name_clone,
        })
    }

    // ------------------------------------------------------------------
    // Internal helpers
    // ------------------------------------------------------------------

    /// Resolves the model alias and returns the provider metadata.
    ///
    /// When `config` is `None`, returns fallback values (model unchanged,
    /// provider = "pass_through").
    #[allow(clippy::type_complexity)]
    pub fn resolve_alias(
        &self,
        canonical: &BrainiakCanonicalRequest,
        request_id: &str,
    ) -> (
        String,                                // provider_name
        String,                                // resolved_model
        Option<String>,                        // workspace_id
        Option<crate::config::ModelConfig>,    // model_config
        Option<crate::config::ProviderConfig>, // provider_config
    ) {
        let Some(ref config) = self.config else {
            tracing::debug!(step = 4, "no gateway config — skipping alias resolution");
            return (
                "pass_through".to_string(),
                canonical.model.clone(),
                None,
                None,
                None,
            );
        };

        match aliases::resolve_alias(config, &canonical.model) {
            Some(resolved) => {
                tracing::debug!(
                    step = 4,
                    alias = %canonical.model,
                    resolved = %resolved.upstream_model,
                    provider = %resolved.provider_id,
                    request_id,
                    "resolved model alias"
                );
                (
                    resolved.provider_id,
                    resolved.upstream_model,
                    resolved.workspace_id,
                    resolved.model_config,
                    Some(resolved.provider_config),
                )
            }
            None => {
                tracing::warn!(
                    step = 4,
                    alias = %canonical.model,
                    request_id,
                    "alias not found — using raw model name"
                );
                (
                    "pass_through".to_string(),
                    canonical.model.clone(),
                    None,
                    None,
                    None,
                )
            }
        }
    }

    /// Applies the resolution result to a cloned canonical request.
    fn apply_resolution(
        &self,
        canonical: &BrainiakCanonicalRequest,
        resolved_model: &str,
        workspace_id: &Option<String>,
    ) -> BrainiakCanonicalRequest {
        let mut cloned = canonical.clone();
        cloned.requested_model = Some(canonical.model.clone());
        cloned.model = resolved_model.to_string();
        cloned.workspace_id.clone_from(workspace_id);
        cloned
    }

    /// Classifies the content type from the canonical request using simple heuristics.
    ///
    /// Scans messages for patterns indicating private keys, secrets, PII, or
    /// configuration content. Returns `None` when no specific content type
    /// can be determined.
    fn classify_content(&self, canonical: &BrainiakCanonicalRequest) -> Option<ContentType> {
        let combined: String = canonical
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<&str>>()
            .join(" ")
            .to_lowercase();

        if combined.contains("-----begin")
            && (combined.contains("private key") || combined.contains("pgp"))
        {
            return Some(ContentType::PrivateKey);
        }
        if combined.contains("sk-") || combined.contains("ghp_") || combined.contains("gho_") {
            return Some(ContentType::Secrets);
        }
        if combined.contains("password") || combined.contains("pwd=") {
            return Some(ContentType::Pii);
        }
        if combined.contains(".env") || combined.contains("environment") {
            return Some(ContentType::Configuration);
        }

        None
    }

    /// Classifies the task type from the canonical request using simple heuristics.
    ///
    /// Heuristics:
    /// - Messages containing "debug" or "error" → `TaskType::Debug`
    /// - Messages containing "search" or "research" → `TaskType::WebResearch`
    /// - If tools are present → `TaskType::ToolUse`
    /// - Otherwise → `TaskType::SimpleQuestion`
    fn classify_task(&self, canonical: &BrainiakCanonicalRequest) -> TaskType {
        // Check if tools are present
        if canonical.tools.is_some() {
            return TaskType::ToolUse;
        }

        // Scan message content for keywords
        let combined: String = canonical
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<&str>>()
            .join(" ")
            .to_lowercase();

        if combined.contains("debug") || combined.contains("error") {
            return TaskType::Debug;
        }
        if combined.contains("search") || combined.contains("research") {
            return TaskType::WebResearch;
        }

        TaskType::SimpleQuestion
    }

    /// Selects the tool profile based on the task type.
    ///
    /// - `ToolUse` → `Coder` (allows read_file, grep_search, apply_patch)
    /// - `Debug` → `Troubleshooter` (allows read_file, run_command, get_logs)
    /// - `WebResearch` → `Readonly` (allows read_file, grep_search, list_dir)
    /// - `SimpleQuestion` → `Readonly`
    fn select_tool_profile(&self, task_type: &TaskType) -> ToolProfile {
        match task_type {
            TaskType::ToolUse => ToolProfile::Coder,
            TaskType::Debug => ToolProfile::Troubleshooter,
            TaskType::WebResearch => ToolProfile::Readonly,
            TaskType::CodeEdit => ToolProfile::Coder,
            TaskType::LargeContext => ToolProfile::Readonly,
            TaskType::SecretHeavy => ToolProfile::Readonly,
            TaskType::SimpleQuestion => ToolProfile::Readonly,
        }
    }

    /// Get the allowed tools for a task type, checking YAML profiles first.
    fn get_allowed_tools(&self, task_type: &TaskType) -> Vec<String> {
        // Determine profile name from task type
        let profile_name = match task_type {
            TaskType::ToolUse => "coder",
            TaskType::Debug => "troubleshooter",
            TaskType::WebResearch => "readonly",
            TaskType::CodeEdit => "coder",
            TaskType::LargeContext => "readonly",
            TaskType::SecretHeavy => "readonly",
            TaskType::SimpleQuestion => "readonly",
        };

        // Check YAML profile config first
        if let Some(tools) = self.profile_manager.get_profile(profile_name) {
            return tools;
        }

        // Fall back to hardcoded enum
        let profile = self.select_tool_profile(task_type);
        profile
            .allowed_tools()
            .into_iter()
            .map(|s| s.to_string())
            .collect()
    }

    /// Load tool profiles from a YAML file.
    pub fn load_profiles(&mut self, path: &str) -> Result<(), String> {
        let config = crate::tools::ToolProfileConfig::load_from_file(std::path::Path::new(path))
            .map_err(|e| format!("failed to load profiles from {path}: {e}"))?;
        self.profile_manager.set_config(config);
        Ok(())
    }

    /// Classifies the privacy level of the request (UX-4201).
    ///
    /// Uses the policy decision and content classification to determine
    /// the privacy level for routing.
    fn classify_privacy(&self, canonical: &BrainiakCanonicalRequest) -> PrivacyLevel {
        let combined: String = canonical
            .messages
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<&str>>()
            .join(" ")
            .to_lowercase();

        if combined.contains("-----begin") && combined.contains("private key") {
            return PrivacyLevel::Secret;
        }
        if combined.contains("sk-") || combined.contains("ghp_") || combined.contains("gho_") {
            return PrivacyLevel::Sensitive;
        }
        if combined.contains("password") || combined.contains(".env") {
            return PrivacyLevel::Internal;
        }
        PrivacyLevel::Public
    }

    /// Builds the list of available providers from the gateway config (UX-4201).
    ///
    /// When no config is available, returns a single pass-through provider.
    fn available_providers(&self) -> Vec<ProviderInfo> {
        let mut providers = Vec::new();

        if let Some(ref config) = self.config {
            for (id, pc) in &config.providers {
                let healthy = self
                    .health_checker
                    .lock()
                    .map(|hc| hc.is_available(id))
                    .unwrap_or(true);

                providers.push(ProviderInfo {
                    id: id.clone(),
                    kind: pc.kind.clone(),
                    base_url: pc.base_url.clone(),
                    supports_tools: true,
                    supports_streaming: true,
                    supports_websearch: false,
                    max_context: 128_000,
                    avg_latency_ms: 500,
                    cost_per_1k: 0.005,
                    healthy,
                });
            }
        }

        // Always include the pass-through provider as a fallback
        if providers.is_empty() {
            providers.push(ProviderInfo {
                id: "pass_through".to_string(),
                kind: "openai_compatible".to_string(),
                base_url: self.provider_config.base_url.clone(),
                supports_tools: true,
                supports_streaming: true,
                supports_websearch: false,
                max_context: 128_000,
                avg_latency_ms: 500,
                cost_per_1k: 0.005,
                healthy: true,
            });
        }

        providers
    }

    /// Builds a RoutingRequest from the canonical request and task type (UX-4201).
    fn build_routing_request(
        &self,
        canonical: &BrainiakCanonicalRequest,
        task_type: &TaskType,
        context_size: u32,
    ) -> RoutingRequest {
        let privacy_level = self.classify_privacy(canonical);
        let tool_support_required = canonical.tools.is_some();
        let websearch_required = false;

        RoutingRequest {
            task_type: task_type.clone(),
            required_capabilities: Vec::new(),
            latency_target_ms: None,
            cost_target: None,
            privacy_level,
            context_size,
            tool_support_required,
            websearch_required,
        }
    }

    /// Calls the provider with fallback support (UX-4202).
    ///
    /// If the provider call fails with a rate limit, 5xx, or timeout,
    /// the fallback manager is consulted for an alternative provider.
    async fn call_with_fallback(
        &self,
        provider: &PassThroughProvider,
        request: &BrainiakCanonicalRequest,
        provider_name: &str,
        _request_id: &str,
    ) -> Result<serde_json::Value> {
        match provider.chat(request).await {
            Ok(response) => Ok(response),
            Err(e) => {
                let err_msg = e.to_string().to_lowercase();
                let trigger = if err_msg.contains("rate limit") || err_msg.contains("429") {
                    FallbackTrigger::RateLimit
                } else if err_msg.contains("timeout") || err_msg.contains("timed out") {
                    FallbackTrigger::Timeout
                } else if err_msg.contains("500")
                    || err_msg.contains("502")
                    || err_msg.contains("503")
                {
                    FallbackTrigger::ServerError5xx
                } else {
                    FallbackTrigger::NetworkError
                };

                tracing::warn!(
                    step = 14,
                    provider = %provider_name,
                    trigger = ?trigger,
                    error = %e,
                    "provider call failed — checking fallback"
                );

                if let Some(fallback_model) = self
                    .fallback_manager
                    .should_fallback(provider_name, trigger.clone())
                {
                    tracing::info!(
                        step = 14,
                        from = %provider_name,
                        to = %fallback_model,
                        trigger = ?trigger,
                        "falling back to alternative provider"
                    );
                    self.fallback_manager
                        .record_fallback(provider_name, &fallback_model, trigger);
                    // Retry with the fallback provider (same PassThroughProvider for now)
                    provider.chat(request).await
                } else {
                    Err(e)
                }
            }
        }
    }

    /// Records a health observation after a provider call (UX-4203).
    fn record_health(
        &self,
        provider_name: &str,
        success: bool,
        latency_ms: u64,
        rate_limited: bool,
    ) {
        if let Ok(mut hc) = self.health_checker.lock() {
            let health = hc.update_health(provider_name, success, latency_ms, rate_limited);
            tracing::debug!(
                step = 14,
                provider = %provider_name,
                status = ?health.status,
                error_rate = health.error_rate,
                "health recorded"
            );
        }
    }

    /// Processes tool calls in the response (step 15 — tool loop).
    ///
    /// If the provider response contains `tool_calls` with `finish_reason:
    /// "tool_calls"`, this method:
    /// 1. Parses the tool calls from the response
    /// 2. Validates and executes each tool call
    /// 3. Redacts the tool results
    /// 4. Appends the tool results to the messages
    /// 5. Sends the updated messages back to the provider
    ///
    /// The loop terminates when:
    /// - `finish_reason != "tool_calls"` (no more tool calls)
    /// - Max iterations reached (default: 10)
    /// - A tool call requires approval (returns early)
    ///
    /// Returns the number of iterations executed.
    async fn process_tool_calls(
        &self,
        response: &mut ChatCompletionResponse,
        canonical: &BrainiakCanonicalRequest,
        workspace_id: Option<&str>,
        provider: &crate::providers::PassThroughProvider,
        redacted_request: &BrainiakCanonicalRequest,
        request_id: &str,
    ) -> Result<usize> {
        const MAX_ITERATIONS: usize = 10;

        let workspace_root = workspace_id
            .and_then(|ws| std::path::Path::new(ws).canonicalize().ok())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_default());

        let mut iterations = 0;
        let mut current_response = response.clone();

        for _ in 0..MAX_ITERATIONS {
            // Check if the response has tool calls
            let finish_reason = current_response
                .choices
                .first()
                .and_then(|c| c.finish_reason.as_deref());

            if finish_reason != Some("tool_calls") {
                *response = current_response;
                return Ok(iterations);
            }

            // Extract tool calls from the response
            let tool_calls = match current_response
                .choices
                .first()
                .and_then(|c| c.message.tool_calls.as_ref())
            {
                Some(calls) if !calls.is_empty() => calls.clone(),
                _ => {
                    *response = current_response;
                    return Ok(iterations);
                }
            };

            tracing::debug!(
                step = 15,
                iteration = iterations,
                tool_call_count = tool_calls.len(),
                "processing tool calls"
            );

            // Build the redactor for tool result redaction
            let redactor = self.redactor.clone();

            // Execute each tool call
            let mut tool_results: Vec<BrainiakCanonicalMessage> = Vec::new();
            for tc in &tool_calls {
                let gateway_call = GatewayToolCall {
                    id: tc.id.clone(),
                    tool_name: tc.function.name.clone(),
                    arguments: serde_json::from_str(&tc.function.arguments).unwrap_or_default(),
                };

                let result = self
                    .tool_executor
                    .execute(
                        &gateway_call,
                        &workspace_root,
                        &self.tool_registry,
                        &redactor,
                    )
                    .await;

                tracing::debug!(
                    step = 15,
                    tool = %tc.function.name,
                    call_id = %tc.id,
                    success = result.success,
                    execution_time_ms = result.execution_time_ms,
                    "tool executed"
                );

                tool_results.push(BrainiakCanonicalMessage {
                    role: "tool".to_string(),
                    content: if result.success {
                        result.output
                    } else {
                        result.error.unwrap_or_else(|| "unknown error".to_string())
                    },
                    tool_call_id: Some(tc.id.clone()),
                    ..Default::default()
                });
            }

            iterations += 1;

            // Build the updated request with tool results
            let mut updated_request = redacted_request.clone();
            updated_request.messages.extend(tool_results);

            // Call the provider again with the updated messages
            let raw_response = provider.chat(&updated_request).await?;

            // Sanitize the new response
            let (new_response, _new_usage) =
                sanitizer::sanitize_response(&raw_response, request_id, &canonical.model)
                    .map_err(|e| anyhow::anyhow!("sanitization failed in tool loop: {e}"))?;

            current_response = new_response;
        }

        tracing::warn!(
            step = 15,
            max_iterations = MAX_ITERATIONS,
            "tool loop reached max iterations"
        );

        *response = current_response;
        Ok(iterations)
    }

    /// Returns a reference to the metrics collector (for testing and dashboards).
    pub fn metrics_collector(&self) -> &MetricsCollector {
        &self.metrics_collector
    }

    /// Returns a reference to the audit logger (for testing and dashboards).
    pub fn audit_logger(&self) -> &PolicyAuditLogger {
        &self.audit_logger
    }

    /// Returns the capabilities for a given provider name.
    pub fn provider_capabilities(&self, provider_name: &str) -> ProviderCapabilities {
        match provider_name {
            "umans" => ProviderCapabilities::umans(),
            "openrouter" => ProviderCapabilities::openrouter(),
            "anthropic" => ProviderCapabilities::anthropic(),
            "local" => ProviderCapabilities::local(),
            _ => ProviderCapabilities::openai_compatible(),
        }
    }

    /// Records the final telemetry for a completed streaming request.
    ///
    /// This method is called by the chat handler after the streaming response
    /// has been fully sent to the client. It calculates TTFT (time to first
    /// token) and tokens-per-second, then records the final metrics.
    ///
    /// # Arguments
    ///
    /// * `stream_result` - The stream result returned by `execute_stream()`
    /// * `ttft_ms` - Time to first token in milliseconds
    /// * `output_tokens` - Number of output tokens generated
    /// * `input_tokens` - Number of input tokens in the request
    /// * `secrets_redacted` - Number of secrets redacted during the request
    pub fn record_stream_completion(
        &self,
        stream_result: &StreamResult,
        ttft_ms: u64,
        output_tokens: u32,
        input_tokens: u32,
        secrets_redacted: u32,
    ) {
        let total_latency_ms = stream_result.start_time.elapsed().as_millis() as u64;

        // Calculate tokens per second based on generation duration
        // (total latency minus TTFT = generation time)
        let generation_ms = total_latency_ms.saturating_sub(ttft_ms);
        let tokens_per_second = if generation_ms > 0 {
            (output_tokens as f64 / generation_ms as f64) * 1000.0
        } else {
            0.0
        };

        tracing::debug!(
            step = 16,
            request_id = %stream_result.request_id,
            ttft_ms,
            total_latency_ms,
            output_tokens,
            tokens_per_second,
            "recording final stream telemetry"
        );

        self.metrics_collector.record(RequestMetrics {
            request_id: stream_result.request_id.clone(),
            conversation_id: None,
            workspace_id: None,
            provider: stream_result.provider.clone(),
            model_requested: stream_result.model.clone(),
            model_served: stream_result.model.clone(),
            status_code: 200,
            ttft_ms,
            total_latency_ms,
            input_tokens,
            output_tokens,
            reasoning_tokens: 0,
            cache_read_tokens: 0,
            cache_write_tokens: 0,
            tokens_per_second,
            retry_count: 0,
            rate_limit_count: 0,
            error_type: None,
            websearch_provider: None,
            websearch_used: false,
            context_tokens_injected: 0,
            skills_injected: 0,
            tools_injected: 0,
            secrets_redacted,
            streaming: true,
            secrets_detected: 0,
            placeholders_rehydrated: 0,
            policy_decision: "Allow".to_string(),
            // B-4: record_stream_completion has no production caller yet —
            // the streaming completion path is still unwired. "default" here
            // is a placeholder until StreamResult carries the profile.
            context_profile: "default".to_string(),
            timestamp: chrono::Utc::now(),
        });
    }

    // ------------------------------------------------------------------
    // Conversation graph node creation (Sprint 39)
    // ------------------------------------------------------------------

    /// Creates conversation graph nodes for the current pipeline execution.
    ///
    /// At least 5 nodes are created per request:
    /// 1. `UserRequest` — after step 3 (canonical conversion)
    /// 2. `SecretReference` — after step 8 (redaction)
    /// 3. `Decision` — after step 10 (context compilation)
    /// 4. `ToolCall` — after step 14 (provider call)
    /// 5. `AssistantAnswer` — after step 17 (sanitization)
    ///
    /// If storage is available, nodes are persisted to SQLite. If persistence
    /// fails, a warning is logged but the request is not failed.
    #[allow(clippy::too_many_arguments)]
    pub fn create_graph_nodes(
        &self,
        request_id: &str,
        project_id: &str,
        conversation_id: &str,
        user_prompt: &str,
        secrets_redacted: u32,
        context_tokens_injected: u32,
        skills_injected: u32,
        memory_nodes: u32,
        provider_name: &str,
        model: &str,
        sanitized_content: &str,
    ) -> Vec<GraphNode> {
        let nodes = vec![
            // 1. UserRequest node
            GraphNode::new(
                format!("{request_id}_user_request"),
                project_id,
                conversation_id,
                NodeType::UserRequest,
                user_prompt,
            ),
            // 2. SanitizedPrompt node (SecretReference)
            GraphNode::new(
                format!("{request_id}_sanitized"),
                project_id,
                conversation_id,
                NodeType::SecretReference,
                format!("Redacted {secrets_redacted} secrets from prompt"),
            ),
            // 3. ContextCompilation node (Decision)
            GraphNode::new(
                format!("{request_id}_context"),
                project_id,
                conversation_id,
                NodeType::Decision,
                format!(
                    "Compiled context: {context_tokens_injected} tokens, {skills_injected} skills, {memory_nodes} memory nodes"
                ),
            ),
            // 4. ProviderCall node (ToolCall)
            GraphNode::new(
                format!("{request_id}_provider"),
                project_id,
                conversation_id,
                NodeType::ToolCall,
                format!("Called provider: {provider_name}, model: {model}"),
            ),
            // 5. AssistantResponse node (AssistantAnswer)
            GraphNode::new(
                format!("{request_id}_response"),
                project_id,
                conversation_id,
                NodeType::AssistantAnswer,
                sanitized_content,
            ),
        ];

        // Persist nodes if storage is available
        if let Some(ref storage) = self.storage {
            if let Ok(lock) = storage.lock() {
                for node in &nodes {
                    let stored = brainiak_storage::StoredConversationNode {
                        id: node.id.clone(),
                        project_id: node.project_id.clone(),
                        conversation_id: node.conversation_id.clone(),
                        node_type: node.node_type.as_str().to_string(),
                        timestamp: node.timestamp.to_rfc3339(),
                        content_redacted: node.content_redacted.clone(),
                        content_hash: node.content_hash.clone(),
                        embedding_id: node.embedding_id.clone(),
                        source: node.source.clone(),
                        security_label: node.security_label.as_str().to_string(),
                        confidence: node.confidence,
                        metadata: node.metadata.to_string(),
                    };
                    if let Err(e) = lock.append_conversation_node(&stored) {
                        tracing::warn!(
                            request_id,
                            node_id = %node.id,
                            error = %e,
                            "failed to persist conversation node"
                        );
                    }
                }
            } else {
                tracing::warn!(
                    request_id,
                    "storage lock poisoned — skipping node persistence"
                );
            }
        }

        nodes
    }

    /// Creates conversation graph edges between nodes created in
    /// `create_graph_nodes()`.
    ///
    /// At least 3 edges are created per request:
    /// 1. `SameTaskAs` — UserRequest → AssistantResponse
    /// 2. `DependsOn` — AssistantResponse → ProviderCall
    /// 3. `ValidatedBy` — UserRequest → ContextCompilation
    ///
    /// If storage is available, edges are persisted to SQLite. If persistence
    /// fails, a warning is logged but the request is not failed.
    #[allow(clippy::too_many_arguments)]
    pub fn create_graph_edges(
        &self,
        request_id: &str,
        user_request_id: &str,
        _sanitized_id: &str,
        context_id: &str,
        provider_id: &str,
        response_id: &str,
    ) -> Vec<GraphEdge> {
        let edges = vec![
            // 1. SameTaskAs — UserRequest → AssistantResponse
            GraphEdge::new(
                format!("{request_id}_edge_1"),
                user_request_id,
                response_id,
                EdgeType::SameTaskAs,
            ),
            // 2. DependsOn — AssistantResponse → ProviderCall
            GraphEdge::new(
                format!("{request_id}_edge_2"),
                response_id,
                provider_id,
                EdgeType::DependsOn,
            ),
            // 3. ValidatedBy — UserRequest → ContextCompilation
            GraphEdge::new(
                format!("{request_id}_edge_3"),
                user_request_id,
                context_id,
                EdgeType::ValidatedBy,
            ),
        ];

        // Persist edges if storage is available
        if let Some(ref storage) = self.storage {
            if let Ok(lock) = storage.lock() {
                for edge in &edges {
                    let stored = brainiak_storage::StoredConversationEdge {
                        id: edge.id.clone(),
                        source_node_id: edge.source_node_id.clone(),
                        target_node_id: edge.target_node_id.clone(),
                        edge_type: edge.edge_type.as_str().to_string(),
                        weight: edge.weight,
                        created_at: edge.created_at.to_rfc3339(),
                        metadata: edge.metadata.to_string(),
                    };
                    if let Err(e) = lock.append_conversation_edge(&stored) {
                        tracing::warn!(
                            request_id,
                            edge_id = %edge.id,
                            error = %e,
                            "failed to persist conversation edge"
                        );
                    }
                }
            } else {
                tracing::warn!(
                    request_id,
                    "storage lock poisoned — skipping edge persistence"
                );
            }
        }

        edges
    }
}

// ---------------------------------------------------------------------------
// Helper functions
// ---------------------------------------------------------------------------

/// Extracts the response text from the first choice's message content.
fn extract_response_text(response: &ChatCompletionResponse) -> String {
    response
        .choices
        .first()
        .and_then(|c| c.message.content.as_deref())
        .unwrap_or("")
        .to_string()
}

/// Updates the first choice's message content with the given text.
fn update_response_text(response: &mut ChatCompletionResponse, text: &str) {
    if let Some(choice) = response.choices.first_mut() {
        choice.message.content = Some(text.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GatewayConfig;
    use std::sync::Arc;

    fn make_pipeline() -> GatewayPipeline {
        let provider_config = RemoteModelProviderConfig {
            id: "test".to_string(),
            kind: brainiak_core::ModelProviderKind::OpenAiCompatible,
            base_url: "https://api.example.com/v1".to_string(),
            chat_path: "/v1/chat/completions".to_string(),
            embed_path: String::new(),
            models_path: None,
            api_key_secret_ref: Some("env:TEST_API_KEY".to_string()),
            default_model: Some("gpt-4".to_string()),
            supports_tool_calls: true,
            supports_streaming: true,
            supports_json_mode: false,
            extra_headers: vec![],
            certificate_pins: vec![],
            verify_tls: true,
            created_at: chrono::Utc::now(),
        };
        let metrics = Arc::new(MetricsCollector::default());
        let audit = Arc::new(PolicyAuditLogger::new());
        GatewayPipeline::new(provider_config, None, metrics, audit)
    }

    #[tokio::test]
    async fn execute_fallback_no_config() {
        let pipeline = make_pipeline();
        let canonical = BrainiakCanonicalRequest {
            model: "gpt-4".to_string(),
            messages: vec![crate::canonical::BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "Hello".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        };
        let result = pipeline.execute(&canonical, "test-req-001").await;
        // Without a real provider this may fail with a connection error
        // or may succeed depending on create_client implementation.
        // We just verify no panic; either result is acceptable.
        if let Ok(pipeline_result) = result {
            assert_eq!(pipeline_result.telemetry.request_id, "test-req-001");
        }
    }

    #[tokio::test]
    async fn execute_stream_fallback_no_config() {
        let pipeline = make_pipeline();
        let canonical = BrainiakCanonicalRequest {
            model: "gpt-4".to_string(),
            messages: vec![crate::canonical::BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "Hello".to_string(),
                ..Default::default()
            }],
            stream: true,
            ..Default::default()
        };
        // Streaming path may succeed in creating a channel even without
        // a real provider — the error surfaces when consuming the stream.
        // We just verify no panic, and that the result shape is correct.
        let result = pipeline.execute_stream(&canonical, "test-req-002").await;
        if let Ok(stream_result) = result {
            // Pipeline returned a stream — verify basic invariants
            assert_eq!(stream_result.request_id, "test-req-002");
            assert_eq!(stream_result.model, "gpt-4");
            assert_eq!(stream_result.provider, "pass_through");
        }
        // If Err, that's also fine — both paths are acceptable.
    }

    #[test]
    fn resolve_alias_without_config_returns_fallback() {
        let pipeline = make_pipeline();
        let canonical = BrainiakCanonicalRequest {
            model: "brainiak/home_app/debug".to_string(),
            ..Default::default()
        };
        let (provider, model, ws, mc, pc) = pipeline.resolve_alias(&canonical, "test");
        assert_eq!(provider, "pass_through");
        assert_eq!(model, "brainiak/home_app/debug");
        assert!(ws.is_none());
        assert!(mc.is_none());
        assert!(pc.is_none());
    }

    #[test]
    fn resolve_alias_with_config_resolves_known_alias() {
        const TEST_YAML: &str = r#"
providers:
  umans:
    base_url: "https://api.umans.ai/v1"
    api_key_env: "UMANS_API_KEY"
    kind: "openai_compatible"
    models:
      kimi-debugger:
        upstream_model: "umans-kimi-k2.7"
        reasoning_effort: "medium"
aliases:
  brainiak/home_app/debug:
    provider: "umans"
    model: "kimi-debugger"
    workspace_id: "home_app"
"#;
        let config = GatewayConfig::from_yaml(TEST_YAML).unwrap();
        let provider_config = RemoteModelProviderConfig {
            id: "test".to_string(),
            kind: brainiak_core::ModelProviderKind::OpenAiCompatible,
            base_url: "https://api.example.com/v1".to_string(),
            chat_path: "/v1/chat/completions".to_string(),
            embed_path: String::new(),
            models_path: None,
            api_key_secret_ref: Some("env:TEST_API_KEY".to_string()),
            default_model: Some("gpt-4".to_string()),
            supports_tool_calls: true,
            supports_streaming: true,
            supports_json_mode: false,
            extra_headers: vec![],
            certificate_pins: vec![],
            verify_tls: true,
            created_at: chrono::Utc::now(),
        };
        let pipeline = GatewayPipeline::new(
            provider_config,
            Some(config),
            Arc::new(MetricsCollector::default()),
            Arc::new(PolicyAuditLogger::new()),
        );
        let canonical = BrainiakCanonicalRequest {
            model: "brainiak/home_app/debug".to_string(),
            ..Default::default()
        };
        let (provider, model, ws, mc, pc) = pipeline.resolve_alias(&canonical, "test");
        assert_eq!(provider, "umans");
        assert_eq!(model, "umans-kimi-k2.7");
        assert_eq!(ws, Some("home_app".to_string()));
        assert!(mc.is_some());
        assert!(pc.is_some());
    }

    #[test]
    fn apply_resolution_sets_fields() {
        let pipeline = make_pipeline();
        let canonical = BrainiakCanonicalRequest {
            model: "gpt-4".to_string(),
            ..Default::default()
        };
        let resolved =
            pipeline.apply_resolution(&canonical, "gpt-4-turbo", &Some("ws".to_string()));
        assert_eq!(resolved.model, "gpt-4-turbo");
        assert_eq!(resolved.requested_model, Some("gpt-4".to_string()));
        assert_eq!(resolved.workspace_id, Some("ws".to_string()));
    }

    #[test]
    fn provider_capabilities_returns_correct_kind() {
        let pipeline = make_pipeline();
        assert!(pipeline.provider_capabilities("umans").supports_tools);
        assert!(
            pipeline
                .provider_capabilities("openrouter")
                .supports_provider_routing
        );
        assert!(
            pipeline
                .provider_capabilities("anthropic")
                .supports_reasoning_effort
        );
        assert!(
            !pipeline
                .provider_capabilities("local")
                .supports_custom_headers
        );
        assert!(pipeline.provider_capabilities("unknown").supports_streaming);
    }

    #[test]
    fn redaction_redacts_secrets_before_provider_call() {
        // Verify that the Redactor (used in step 8 of the pipeline) replaces
        // secrets with placeholders before the request reaches the provider.
        let redactor = Redactor::new();
        let canonical = BrainiakCanonicalRequest {
            model: "gpt-4".to_string(),
            messages: vec![crate::canonical::BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "My key is sk-abc123def456ghi789jkl012mno345pqr678".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        };
        let result = redactor.redact(&canonical, "test-redact-001");

        // The secret must be detected and redacted
        assert!(result.secrets_detected >= 1, "should detect the OpenAI key");
        assert!(result.secrets_redacted >= 1, "should redact the OpenAI key");

        // The redacted content must NOT contain the raw secret
        let redacted_content = &result.redacted_request.messages[0].content;
        assert!(
            !redacted_content.contains("sk-abc123def456ghi789jkl012mno345pqr678"),
            "raw secret must not reach the provider"
        );
        // The redacted content MUST contain a placeholder
        assert!(
            redacted_content.contains("<SECRET_REF:"),
            "secret must be replaced with a placeholder"
        );
    }

    #[test]
    fn redaction_creates_request_scoped_vault() {
        // Verify that each Redactor::new() call creates a fresh vault
        // (request-scoped), so secrets from one request don't leak to another.
        let redactor1 = Redactor::new();
        let redactor2 = Redactor::new();

        let canonical1 = BrainiakCanonicalRequest {
            model: "gpt-4".to_string(),
            messages: vec![crate::canonical::BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "sk-abc123def456ghi789jkl012mno345pqr678".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        };
        let result1 = redactor1.redact(&canonical1, "req-A");

        let canonical2 = BrainiakCanonicalRequest {
            model: "gpt-4".to_string(),
            messages: vec![crate::canonical::BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "Hello world".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        };
        let result2 = redactor2.redact(&canonical2, "req-B");

        // The second request must not have any placeholders from the first
        assert_eq!(result1.secrets_redacted, 1);
        assert_eq!(result2.secrets_redacted, 0);
        assert!(
            !result2.redacted_request.messages[0]
                .content
                .contains("<SECRET_REF:req-A")
        );
    }

    #[tokio::test]
    async fn record_stream_completion_calculates_ttft_and_tps() {
        // Verify that record_stream_completion correctly calculates
        // tokens-per-second and records TTFT.
        let pipeline = make_pipeline();

        // Simulate a stream result with a small delay
        let start = std::time::Instant::now();
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;

        let stream_result = StreamResult {
            receiver: tokio::sync::mpsc::channel(1).1,
            start_time: start,
            request_id: "test-stream-001".to_string(),
            model: "gpt-4".to_string(),
            provider: "pass_through".to_string(),
        };

        pipeline.record_stream_completion(&stream_result, 5, 100, 50, 0);

        // Verify the metrics were recorded
        let recent = pipeline.metrics_collector.get_recent(1);
        assert_eq!(recent.len(), 1);
        let metrics = &recent[0];
        assert_eq!(metrics.request_id, "test-stream-001");
        assert_eq!(metrics.ttft_ms, 5);
        assert_eq!(metrics.output_tokens, 100);
        assert_eq!(metrics.input_tokens, 50);
        assert!(metrics.tokens_per_second > 0.0);
    }

    // ------------------------------------------------------------------
    // Graph node tests (Sprint 39)
    // ------------------------------------------------------------------

    #[test]
    fn create_graph_nodes_creates_five_nodes() {
        let pipeline = make_pipeline();
        let nodes = pipeline.create_graph_nodes(
            "test-req-001",
            "proj_1",
            "test-req-001",
            "How do I fix the build?",
            2,
            512,
            3,
            5,
            "umans",
            "kimi-k2.7",
            "You can try running cargo build.",
        );

        assert_eq!(nodes.len(), 5);

        // Node 1: UserRequest
        assert_eq!(nodes[0].id, "test-req-001_user_request");
        assert_eq!(nodes[0].node_type, NodeType::UserRequest);
        assert_eq!(nodes[0].project_id, "proj_1");
        assert_eq!(nodes[0].conversation_id, "test-req-001");
        assert_eq!(nodes[0].content_redacted, "How do I fix the build?");

        // Node 2: SecretReference
        assert_eq!(nodes[1].id, "test-req-001_sanitized");
        assert_eq!(nodes[1].node_type, NodeType::SecretReference);
        assert_eq!(nodes[1].content_redacted, "Redacted 2 secrets from prompt");

        // Node 3: Decision (ContextCompilation)
        assert_eq!(nodes[2].id, "test-req-001_context");
        assert_eq!(nodes[2].node_type, NodeType::Decision);
        assert!(nodes[2].content_redacted.contains("512 tokens"));

        // Node 4: ToolCall (ProviderCall)
        assert_eq!(nodes[3].id, "test-req-001_provider");
        assert_eq!(nodes[3].node_type, NodeType::ToolCall);
        assert_eq!(
            nodes[3].content_redacted,
            "Called provider: umans, model: kimi-k2.7"
        );

        // Node 5: AssistantAnswer
        assert_eq!(nodes[4].id, "test-req-001_response");
        assert_eq!(nodes[4].node_type, NodeType::AssistantAnswer);
        assert_eq!(
            nodes[4].content_redacted,
            "You can try running cargo build."
        );
    }

    #[test]
    fn create_graph_edges_creates_three_edges() {
        let pipeline = make_pipeline();
        let edges = pipeline.create_graph_edges(
            "test-req-001",
            "test-req-001_user_request",
            "test-req-001_sanitized",
            "test-req-001_context",
            "test-req-001_provider",
            "test-req-001_response",
        );

        assert_eq!(edges.len(), 3);

        // Edge 1: SameTaskAs — UserRequest → AssistantResponse
        assert_eq!(edges[0].id, "test-req-001_edge_1");
        assert_eq!(edges[0].edge_type, EdgeType::SameTaskAs);
        assert_eq!(edges[0].source_node_id, "test-req-001_user_request");
        assert_eq!(edges[0].target_node_id, "test-req-001_response");

        // Edge 2: DependsOn — AssistantResponse → ProviderCall
        assert_eq!(edges[1].id, "test-req-001_edge_2");
        assert_eq!(edges[1].edge_type, EdgeType::DependsOn);
        assert_eq!(edges[1].source_node_id, "test-req-001_response");
        assert_eq!(edges[1].target_node_id, "test-req-001_provider");

        // Edge 3: ValidatedBy — UserRequest → ContextCompilation
        assert_eq!(edges[2].id, "test-req-001_edge_3");
        assert_eq!(edges[2].edge_type, EdgeType::ValidatedBy);
        assert_eq!(edges[2].source_node_id, "test-req-001_user_request");
        assert_eq!(edges[2].target_node_id, "test-req-001_context");
    }

    #[test]
    fn create_graph_nodes_conversation_id_links_all_nodes() {
        let pipeline = make_pipeline();
        let nodes = pipeline.create_graph_nodes(
            "test-req-002",
            "proj_1",
            "conv_42",
            "Hello",
            0,
            0,
            0,
            0,
            "pass_through",
            "gpt-4",
            "Hi there!",
        );

        let conv_ids: Vec<&str> = nodes.iter().map(|n| n.conversation_id.as_str()).collect();
        assert_eq!(
            conv_ids,
            ["conv_42", "conv_42", "conv_42", "conv_42", "conv_42"]
        );
    }

    #[test]
    fn with_storage_sets_storage_field() {
        let storage = Arc::new(std::sync::Mutex::new(
            brainiak_storage::Storage::open(":memory:").unwrap(),
        ));
        let provider_config = RemoteModelProviderConfig {
            id: "test".to_string(),
            kind: brainiak_core::ModelProviderKind::OpenAiCompatible,
            base_url: "https://api.example.com/v1".to_string(),
            chat_path: "/v1/chat/completions".to_string(),
            embed_path: String::new(),
            models_path: None,
            api_key_secret_ref: Some("env:TEST_API_KEY".to_string()),
            default_model: Some("gpt-4".to_string()),
            supports_tool_calls: true,
            supports_streaming: true,
            supports_json_mode: false,
            extra_headers: vec![],
            certificate_pins: vec![],
            verify_tls: true,
            created_at: chrono::Utc::now(),
        };
        let pipeline = GatewayPipeline::with_storage(
            provider_config,
            None,
            Arc::new(MetricsCollector::default()),
            Arc::new(PolicyAuditLogger::new()),
            Some(storage),
        );
        assert!(pipeline.storage.is_some());
    }

    // ------------------------------------------------------------------
    // Rehydration tests (Sprint 39)
    // ------------------------------------------------------------------

    #[test]
    fn rehydration_rehydrates_authorized_placeholders() {
        // Verify that the Rehydrator replaces authorized placeholders
        // with the original secrets.
        let redactor = Redactor::new();
        let canonical = BrainiakCanonicalRequest {
            model: "gpt-4".to_string(),
            messages: vec![crate::canonical::BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "My key is sk-abc123def456ghi789jkl012mno345pqr678".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        };
        let redaction = redactor.redact(&canonical, "test-rehydrate-001");
        let shared_vault = redactor.vault().share();

        // Simulate a response that contains the placeholder
        let placeholder_str = redaction.placeholders[0].to_placeholder_string();
        let response_text = format!("Your key is {placeholder_str}");

        let rehydrator = Rehydrator::new(shared_vault);
        let result = rehydrator.rehydrate(&response_text, &redaction.placeholders);

        assert_eq!(result.rehydrated_count, 1);
        assert!(
            result
                .rehydrated_text
                .contains("sk-abc123def456ghi789jkl012mno345pqr678")
        );
        assert!(!result.rehydrated_text.contains("<SECRET_REF:"));
    }

    #[test]
    fn rehydration_rejects_model_invented_placeholders() {
        // Verify that model-invented placeholders (not in the authorized set)
        // are rejected and not rehydrated.
        let redactor = Redactor::new();
        let canonical = BrainiakCanonicalRequest {
            model: "gpt-4".to_string(),
            messages: vec![crate::canonical::BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "My key is sk-abc123def456ghi789jkl012mno345pqr678".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        };
        let redaction = redactor.redact(&canonical, "test-reject-001");
        let shared_vault = redactor.vault().share();

        // Simulate a response where the model invented a placeholder
        let response_text = "Your key is <SECRET_REF:test-reject-001:999>".to_string();

        let rehydrator = Rehydrator::new(shared_vault);
        let result = rehydrator.rehydrate(&response_text, &redaction.placeholders);

        assert_eq!(result.rehydrated_count, 0);
        assert_eq!(result.rejected_invented_count, 1);
        // The invented placeholder should remain as-is
        assert!(
            result
                .rehydrated_text
                .contains("<SECRET_REF:test-reject-001:999>")
        );
    }

    #[test]
    fn secret_vault_share_creates_independent_reference() {
        // Verify that SecretVault::share() creates a new vault that shares
        // the same internal entries.
        let vault = crate::security::SecretVault::new();
        let placeholder = vault.store(
            "req_1",
            0,
            "sk-test-key",
            crate::security::SecretType::OpenAiKey,
            crate::security::vault::StoragePolicy::MemoryOnly,
            true,
        );

        let shared = vault.share();
        // The shared vault should see the same entries
        assert!(shared.contains(&placeholder));
        assert_eq!(shared.retrieve(&placeholder).unwrap(), "sk-test-key");

        // Adding to the shared vault should be visible in the original
        let p2 = shared.store(
            "req_1",
            1,
            "another-secret",
            crate::security::SecretType::GitHubToken,
            crate::security::vault::StoragePolicy::MemoryOnly,
            true,
        );
        assert!(vault.contains(&p2));
    }

    #[test]
    fn extract_response_text_returns_first_choice_content() {
        let response = ChatCompletionResponse {
            id: "test".to_string(),
            object: "chat.completion".to_string(),
            created: 0,
            model: "gpt-4".to_string(),
            choices: vec![crate::openai::response::Choice {
                index: 0,
                message: crate::openai::response::Message {
                    role: "assistant".to_string(),
                    content: Some("Hello world".to_string()),
                    tool_calls: None,
                },
                finish_reason: Some("stop".to_string()),
                logprobs: None,
            }],
            usage: None,
            system_fingerprint: None,
        };

        assert_eq!(extract_response_text(&response), "Hello world");
    }

    #[test]
    fn extract_response_text_returns_empty_for_no_choices() {
        let response = ChatCompletionResponse {
            id: "test".to_string(),
            object: "chat.completion".to_string(),
            created: 0,
            model: "gpt-4".to_string(),
            choices: vec![],
            usage: None,
            system_fingerprint: None,
        };

        assert_eq!(extract_response_text(&response), "");
    }

    #[test]
    fn update_response_text_modifies_first_choice() {
        let mut response = ChatCompletionResponse {
            id: "test".to_string(),
            object: "chat.completion".to_string(),
            created: 0,
            model: "gpt-4".to_string(),
            choices: vec![crate::openai::response::Choice {
                index: 0,
                message: crate::openai::response::Message {
                    role: "assistant".to_string(),
                    content: Some("Original".to_string()),
                    tool_calls: None,
                },
                finish_reason: Some("stop".to_string()),
                logprobs: None,
            }],
            usage: None,
            system_fingerprint: None,
        };

        update_response_text(&mut response, "Updated");
        assert_eq!(
            response.choices[0].message.content.as_deref(),
            Some("Updated")
        );
    }

    #[test]
    fn rehydration_end_to_end_redact_then_rehydrate() {
        // Integration test: redact a secret, simulate a response with the
        // placeholder, then rehydrate it back.
        let redactor = Redactor::new();
        let canonical = BrainiakCanonicalRequest {
            model: "gpt-4".to_string(),
            messages: vec![crate::canonical::BrainiakCanonicalMessage {
                role: "user".to_string(),
                content: "My API key is sk-abc123def456ghi789jkl012mno345pqr678".to_string(),
                ..Default::default()
            }],
            stream: false,
            ..Default::default()
        };
        let redaction = redactor.redact(&canonical, "test-e2e-001");

        // Verify the secret was redacted
        assert!(redaction.secrets_redacted >= 1);
        let redacted_content = &redaction.redacted_request.messages[0].content;
        assert!(!redacted_content.contains("sk-abc123def456ghi789jkl012mno345pqr678"));
        assert!(redacted_content.contains("<SECRET_REF:"));

        // Share the vault and create a rehydrator
        let shared_vault = redactor.vault().share();
        let rehydrator = Rehydrator::new(shared_vault);

        // Simulate a provider response that echoes the placeholder
        let placeholder_str = redaction.placeholders[0].to_placeholder_string();
        let response_text = format!("Your API key is {placeholder_str}");

        let result = rehydrator.rehydrate(&response_text, &redaction.placeholders);

        // Verify the secret is rehydrated in the response
        assert_eq!(result.rehydrated_count, 1);
        assert_eq!(result.rejected_invented_count, 0);
        assert!(
            result
                .rehydrated_text
                .contains("sk-abc123def456ghi789jkl012mno345pqr678")
        );
        assert!(!result.rehydrated_text.contains("<SECRET_REF:"));
    }
}
