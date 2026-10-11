//! Brainiak Harness — agent loop with Context-as-a-Variable.
//!
//! Sprint 76 core: tool registry abstraction, context section engine,
//! per-provider cache policy, hybrid tool masking, and the headless loop.
//!
//! The harness is a *consumer* of the existing MCP tool registry and the
//! memory system — it never re-implements them.

pub mod budgets;
pub mod cache_policy;
pub mod compaction;
pub mod context;
pub mod distillation;
pub mod events;
pub mod hooks;
pub mod lifecycle;
pub mod loop_;
pub mod masking;
pub mod memory_store;
pub mod metrics;
pub mod provider_contract;
pub mod skills;
pub mod tool_provider;

pub use budgets::{
    BudgetDimension, BudgetError, BudgetExhaustedEvent, BudgetLimits, BudgetTracker,
};
pub use cache_policy::{CacheMode, CachePolicy, CacheStats};
pub use context::{ContextBuilder, ContextError, Section, SectionContent};
pub use events::{HarnessEvent, TaskStatus};
pub use hooks::{HookBus, HookOutcome, HooksConfig};
pub use lifecycle::{
    LifecycleStore, QueuedTask, ReplayReport, ResumeCheck, ResumeContext, ResumeFingerprint,
    StoredCheckpoint,
};
pub use loop_::{HarnessConfig, HarnessLoop};
pub use masking::{MaskStrategy, ToolMask};
pub use provider_contract::{
    DeclaredProvider, HarnessCompositionError, HarnessProviderKind, HarnessProviderSet,
};
pub use tool_provider::{ToolProvider, ToolProviderError};

use anyhow::Result;

/// Resolved tool provider type used by the loop.
///
/// The default provider wraps the MCP registry (`brainiak-mcp`), giving the
/// loop access to all 25 public + 9 internal tools without re-implementing
/// dispatch.
pub struct Harness;

impl Harness {
    /// Run a task end to end with the default configuration.
    ///
    /// Convenience wrapper used by the CLI (`brainiak run --task ...`).
    pub async fn run_task(
        task: &str,
        provider: std::sync::Arc<dyn ToolProvider>,
        model_client: std::sync::Arc<dyn brainiak_models::ModelClient>,
        config: HarnessConfig,
        event_tx: tokio::sync::mpsc::Sender<HarnessEvent>,
    ) -> Result<(TaskStatus, HarnessLoopOutput)> {
        let mut loop_ = HarnessLoop::new(provider, model_client, config, event_tx);
        let result = loop_.run(task).await?;
        let status = result.status;
        Ok((
            status,
            HarnessLoopOutput {
                summary: result.summary,
                total_usage: result.total_usage,
                session_hit_rate: result.cache_ledger.session_hit_rate(),
            },
        ))
    }
}

/// Aggregated output for callers that only need the essentials.
#[derive(Debug, Clone, serde::Serialize)]
pub struct HarnessLoopOutput {
    pub summary: String,
    pub total_usage: loop_::TokenTotals,
    pub session_hit_rate: f64,
}
