//! Autopilot runtime budgets and kill semantics (S103-002).
//!
//! Enforces token, cost, wall-clock, tool-call, and mutation budgets during a
//! harness run. Exhaustion produces a structured, content-free terminal event
//! and a recoverable state; the kill switch cancels every pending decision at
//! once. Budget decisions never see prompts, keys, or workspace content.

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use thiserror::Error;

/// Which budget dimension was exhausted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetDimension {
    Tokens,
    Cost,
    WallClock,
    ToolCalls,
    Mutations,
}

impl BudgetDimension {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Tokens => "tokens",
            Self::Cost => "cost",
            Self::WallClock => "wall_clock",
            Self::ToolCalls => "tool_calls",
            Self::Mutations => "mutations",
        }
    }
}

/// Runtime budget limits for one harness run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetLimits {
    /// Maximum total prompt + completion tokens.
    pub max_tokens: u64,
    /// Maximum estimated cost in micro-USD (integer math avoids float drift).
    pub max_cost_micro_usd: u64,
    /// Maximum wall-clock time for the whole run.
    pub max_duration: Duration,
    /// Maximum tool calls.
    pub max_tool_calls: u64,
    /// Maximum destructive mutations (checkpoints gated separately).
    pub max_mutations: u64,
}

impl BudgetLimits {
    /// Unlimited budget (only `max_steps` from the loop still applies).
    pub fn unlimited() -> Self {
        Self {
            max_tokens: u64::MAX,
            max_cost_micro_usd: u64::MAX,
            max_duration: Duration::MAX,
            max_tool_calls: u64::MAX,
            max_mutations: u64::MAX,
        }
    }
}

impl Default for BudgetLimits {
    fn default() -> Self {
        Self {
            max_tokens: 200_000,
            max_cost_micro_usd: 5_000_000, // $5.00
            max_duration: Duration::from_secs(15 * 60),
            max_tool_calls: 200,
            max_mutations: 50,
        }
    }
}

#[derive(Debug, Error, PartialEq)]
pub enum BudgetError {
    #[error("budget exhausted: {0:?}")]
    Exhausted(BudgetDimension),
    #[error("run killed by kill switch")]
    Killed,
}

/// Structured terminal event emitted on exhaustion. Contains counters and
/// identifiers only — never prompt text, keys, or workspace content.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BudgetExhaustedEvent {
    pub dimension: BudgetDimension,
    pub limit: u64,
    pub observed: u64,
    pub session_id: String,
}

/// Running budget state for one harness run.
pub struct BudgetTracker {
    limits: BudgetLimits,
    session_id: String,
    started_at: Instant,
    prompt_tokens: u64,
    completion_tokens: u64,
    cost_micro_usd: u64,
    tool_calls: u64,
    mutations: u64,
    killed: bool,
}

impl BudgetTracker {
    pub fn new(limits: BudgetLimits, session_id: impl Into<String>) -> Self {
        Self {
            limits,
            session_id: session_id.into(),
            started_at: Instant::now(),
            prompt_tokens: 0,
            completion_tokens: 0,
            cost_micro_usd: 0,
            tool_calls: 0,
            mutations: 0,
            killed: false,
        }
    }

    /// Activate the kill switch: every subsequent admission is denied.
    pub fn kill(&mut self) {
        self.killed = true;
    }

    pub fn is_killed(&self) -> bool {
        self.killed
    }

    fn exhausted(&self, dimension: BudgetDimension, limit: u64, observed: u64) -> BudgetError {
        let _ = dimension;
        let _ = limit;
        let _ = observed;
        if self.killed {
            BudgetError::Killed
        } else {
            BudgetError::Exhausted(dimension)
        }
    }

    /// Record token usage from a model response.
    pub fn record_tokens(&mut self, prompt_tokens: u64, completion_tokens: u64) {
        self.prompt_tokens += prompt_tokens;
        self.completion_tokens += completion_tokens;
    }

    /// Record estimated cost in micro-USD.
    pub fn record_cost(&mut self, cost_micro_usd: u64) {
        self.cost_micro_usd += cost_micro_usd;
    }

    /// Record one tool call.
    pub fn record_tool_call(&mut self) {
        self.tool_calls += 1;
    }

    /// Record one destructive mutation.
    pub fn record_mutation(&mut self) {
        self.mutations += 1;
    }

    /// Structured terminal event for the first exhausted dimension.
    pub fn terminal_event(&self, error: &BudgetError) -> BudgetExhaustedEvent {
        let (dimension, limit, observed) = match error {
            BudgetError::Killed => (BudgetDimension::WallClock, 0, 0),
            BudgetError::Exhausted(dimension) => match dimension {
                BudgetDimension::Tokens => (
                    *dimension,
                    self.limits.max_tokens,
                    self.prompt_tokens + self.completion_tokens,
                ),
                BudgetDimension::Cost => (
                    *dimension,
                    self.limits.max_cost_micro_usd,
                    self.cost_micro_usd,
                ),
                BudgetDimension::WallClock => (
                    *dimension,
                    self.limits.max_duration.as_millis() as u64,
                    self.started_at.elapsed().as_millis() as u64,
                ),
                BudgetDimension::ToolCalls => {
                    (*dimension, self.limits.max_tool_calls, self.tool_calls)
                }
                BudgetDimension::Mutations => {
                    (*dimension, self.limits.max_mutations, self.mutations)
                }
            },
        };
        BudgetExhaustedEvent {
            dimension,
            limit,
            observed,
            session_id: self.session_id.clone(),
        }
    }

    /// Admission check before the next model step.
    pub fn admit_step(&self) -> Result<(), BudgetError> {
        if self.killed {
            return Err(BudgetError::Killed);
        }
        let total = self.prompt_tokens + self.completion_tokens;
        if total >= self.limits.max_tokens {
            return Err(self.exhausted(BudgetDimension::Tokens, self.limits.max_tokens, total));
        }
        if self.cost_micro_usd >= self.limits.max_cost_micro_usd {
            return Err(self.exhausted(
                BudgetDimension::Cost,
                self.limits.max_cost_micro_usd,
                self.cost_micro_usd,
            ));
        }
        if self.started_at.elapsed() >= self.limits.max_duration {
            return Err(self.exhausted(
                BudgetDimension::WallClock,
                self.limits.max_duration.as_millis() as u64,
                self.started_at.elapsed().as_millis() as u64,
            ));
        }
        Ok(())
    }

    /// Admission check before a tool call.
    pub fn admit_tool_call(&self) -> Result<(), BudgetError> {
        if self.killed {
            return Err(BudgetError::Killed);
        }
        if self.tool_calls >= self.limits.max_tool_calls {
            return Err(self.exhausted(
                BudgetDimension::ToolCalls,
                self.limits.max_tool_calls,
                self.tool_calls,
            ));
        }
        Ok(())
    }

    /// Admission check before a destructive mutation. Mutations also require
    /// a policy-approved checkpoint, enforced by the caller via the policy
    /// engine — this gate only enforces the count.
    pub fn admit_mutation(&self) -> Result<(), BudgetError> {
        if self.killed {
            return Err(BudgetError::Killed);
        }
        if self.mutations >= self.limits.max_mutations {
            return Err(self.exhausted(
                BudgetDimension::Mutations,
                self.limits.max_mutations,
                self.mutations,
            ));
        }
        Ok(())
    }

    pub fn totals(&self) -> (u64, u64) {
        (self.prompt_tokens, self.completion_tokens)
    }

    pub fn elapsed(&self) -> Duration {
        self.started_at.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tracker(limits: BudgetLimits) -> BudgetTracker {
        BudgetTracker::new(limits, "session-budget")
    }

    #[test]
    fn default_budget_admits_first_step() {
        let tracker = tracker(BudgetLimits::default());
        assert!(tracker.admit_step().is_ok());
        assert!(tracker.admit_tool_call().is_ok());
        assert!(tracker.admit_mutation().is_ok());
    }

    #[test]
    fn token_budget_stops_the_loop_with_structured_event() {
        let mut limits = BudgetLimits::unlimited();
        limits.max_tokens = 100;
        let mut tracker = tracker(limits);
        tracker.record_tokens(60, 40);
        let error = tracker.admit_step().unwrap_err();
        assert_eq!(error, BudgetError::Exhausted(BudgetDimension::Tokens));

        let event = tracker.terminal_event(&error);
        assert_eq!(event.dimension, BudgetDimension::Tokens);
        assert_eq!(event.limit, 100);
        assert_eq!(event.observed, 100);
        assert_eq!(event.session_id, "session-budget");
        // No prompt/workspace content in the terminal event.
        let json = serde_json::to_string(&event).unwrap();
        assert!(!json.contains("task"), "event must stay content-free");
    }

    #[test]
    fn cost_budget_uses_exact_integer_math() {
        let mut limits = BudgetLimits::unlimited();
        limits.max_cost_micro_usd = 1_000;
        let mut tracker = tracker(limits);
        tracker.record_cost(600);
        assert!(tracker.admit_step().is_ok());
        tracker.record_cost(400);
        assert_eq!(
            tracker.admit_step().unwrap_err(),
            BudgetError::Exhausted(BudgetDimension::Cost)
        );
    }

    #[test]
    fn tool_and_mutation_budgets_gate_independently() {
        let mut limits = BudgetLimits::unlimited();
        limits.max_tool_calls = 2;
        limits.max_mutations = 1;
        let mut tracker = tracker(limits);
        tracker.record_tool_call();
        tracker.record_tool_call();
        assert_eq!(
            tracker.admit_tool_call().unwrap_err(),
            BudgetError::Exhausted(BudgetDimension::ToolCalls)
        );
        // Tool budget exhausted does not block mutation admission.
        assert!(tracker.admit_mutation().is_ok());
        tracker.record_mutation();
        assert_eq!(
            tracker.admit_mutation().unwrap_err(),
            BudgetError::Exhausted(BudgetDimension::Mutations)
        );
    }

    #[test]
    fn wall_clock_budget_expires() {
        let mut limits = BudgetLimits::unlimited();
        limits.max_duration = Duration::from_millis(0);
        let tracker = tracker(limits);
        std::thread::sleep(Duration::from_millis(2));
        assert_eq!(
            tracker.admit_step().unwrap_err(),
            BudgetError::Exhausted(BudgetDimension::WallClock)
        );
    }

    #[test]
    fn kill_switch_denies_every_admission() {
        let mut tracker = tracker(BudgetLimits::unlimited());
        tracker.kill();
        assert!(tracker.is_killed());
        assert_eq!(tracker.admit_step().unwrap_err(), BudgetError::Killed);
        assert_eq!(tracker.admit_tool_call().unwrap_err(), BudgetError::Killed);
        assert_eq!(tracker.admit_mutation().unwrap_err(), BudgetError::Killed);
        let event = tracker.terminal_event(&BudgetError::Killed);
        assert_eq!(event.dimension, BudgetDimension::WallClock);
    }

    #[test]
    fn unlimited_budget_never_exhausts() {
        let mut tracker = tracker(BudgetLimits::unlimited());
        for _ in 0..10_000 {
            tracker.record_tokens(1000, 1000);
            tracker.record_cost(1000);
            tracker.record_tool_call();
            tracker.record_mutation();
        }
        assert!(tracker.admit_step().is_ok());
    }
}
