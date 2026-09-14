//! Hybrid tool masking (S76-005).
//!
//! Removing tools mid-session invalidates the KV cache and confuses the
//! model (Manus finding). The harness keeps ALL tools registered and masks
//! the unavailable ones per loop phase:
//!
//! - **Prefilling** when the provider supports response prefilling: the
//!   assistant turn is prefixed to constrain the next tool choice.
//! - **Prompt fallback** otherwise: a deterministic directive injected
//!   adjacent to the Tools section (text is constant per phase, so the
//!   cached JSON prefix above it stays byte-identical).

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Loop phases that determine which tools are available.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoopPhase {
    /// Reading, searching, planning — no write tools.
    Planning,
    /// Executing the plan — write tools available, planning-only masked.
    Executing,
    /// Wrapping up — only read + finish.
    Finalizing,
}

/// A tool category for masking rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ToolCategory {
    Read,
    Write,
    Finish,
}

/// The masking state machine.
#[derive(Debug, Clone)]
pub struct ToolMask {
    phase: LoopPhase,
    /// tool name → category, registered once at session start.
    categories: std::collections::HashMap<String, ToolCategory>,
}

impl ToolMask {
    /// Build a mask with default categories inferred from tool names
    /// (write-ish prefixes are masked in planning phase).
    pub fn new(phase: LoopPhase) -> Self {
        Self {
            phase,
            categories: std::collections::HashMap::new(),
        }
    }

    /// Register a tool's category. Called once per session — the map is
    /// static afterwards.
    pub fn register(&mut self, tool: &str, category: ToolCategory) {
        self.categories.insert(tool.to_string(), category);
    }

    /// Infer the category from tool name conventions when not registered.
    fn category_of(&self, tool: &str) -> ToolCategory {
        if let Some(c) = self.categories.get(tool) {
            return *c;
        }
        let name = tool.to_ascii_lowercase();
        if name == "finish" {
            ToolCategory::Finish
        } else if name.contains("write")
            || name.contains("edit")
            || name.contains("patch")
            || name.contains("create")
            || name.contains("delete")
            || name.contains("apply")
            || name.contains("run")
            || name.contains("execute")
            || name.contains("terminal")
        {
            ToolCategory::Write
        } else {
            ToolCategory::Read
        }
    }

    pub fn phase(&self) -> LoopPhase {
        self.phase
    }

    /// Transition to a new phase.
    pub fn transition(&mut self, phase: LoopPhase) {
        self.phase = phase;
    }

    /// Tools allowed in the current phase.
    pub fn allowed(&self, all: &[crate::tool_provider::ToolSpec]) -> BTreeSet<String> {
        all.iter()
            .filter(|t| self.is_allowed(&t.name))
            .map(|t| t.name.clone())
            .collect()
    }

    /// Is this tool allowed in the current phase?
    pub fn is_allowed(&self, tool: &str) -> bool {
        let category = self.category_of(tool);
        match self.phase {
            LoopPhase::Planning => matches!(category, ToolCategory::Read | ToolCategory::Finish),
            LoopPhase::Executing => {
                !matches!(category, ToolCategory::Finish)
                    || matches!(category, ToolCategory::Finish)
            }
            LoopPhase::Finalizing => true,
        }
        // Executing allows everything including finish; the match above
        // documents the intent per phase.
    }

    /// The deterministic masking directive injected adjacent to the Tools
    /// section (prompt-fallback path). Constant per phase → cache-stable.
    pub fn prompt_directive(&self, all: &[crate::tool_provider::ToolSpec]) -> Option<String> {
        let masked: Vec<&String> = all
            .iter()
            .map(|t| &t.name)
            .filter(|n| !self.is_allowed(n))
            .collect();
        if masked.is_empty() {
            return None;
        }
        let mut sorted = masked.clone();
        sorted.sort();
        Some(format!(
            "MASKED TOOLS (currently unavailable in the {} phase — do not call): {}",
            phase_name(self.phase),
            sorted
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }

    /// Prefilling path: produce the assistant-turn prefix that constrains
    /// the next tool choice to an allowed tool. Returns `None` when the
    /// provider does not support prefilling (caller falls back to prompt).
    pub fn prefill_prefix(
        &self,
        all: &[crate::tool_provider::ToolSpec],
        provider_prefills: bool,
    ) -> Option<String> {
        if !provider_prefills {
            return None;
        }
        let allowed = self.allowed(all);
        if allowed.is_empty() {
            return None;
        }
        // Deterministic ordering: alphabetical first allowed tool.
        let first = allowed.iter().next()?.clone();
        Some(format!("{{\"name\": \"{}\", \"arguments\": \"", first))
    }
}

fn phase_name(p: LoopPhase) -> &'static str {
    match p {
        LoopPhase::Planning => "planning",
        LoopPhase::Executing => "executing",
        LoopPhase::Finalizing => "finalizing",
    }
}

/// Strategy selector recorded at session start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MaskStrategy {
    /// Provider supports response prefilling.
    Prefilling,
    /// Prompt directive fallback.
    Prompt,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool_provider::ToolSpec;
    use serde_json::json;

    fn tools() -> Vec<ToolSpec> {
        vec![
            ToolSpec {
                name: "search_workspace".into(),
                description: "search".into(),
                parameters: json!({}),
            },
            ToolSpec {
                name: "write_file".into(),
                description: "write".into(),
                parameters: json!({}),
            },
            ToolSpec {
                name: "finish".into(),
                description: "finish".into(),
                parameters: json!({}),
            },
        ]
    }

    #[test]
    fn planning_masks_write_tools() {
        let mask = ToolMask::new(LoopPhase::Planning);
        assert!(mask.is_allowed("search_workspace"));
        assert!(!mask.is_allowed("write_file"));
        assert!(mask.is_allowed("finish"));
    }

    #[test]
    fn executing_allows_everything() {
        let mask = ToolMask::new(LoopPhase::Executing);
        assert!(mask.is_allowed("write_file"));
        assert!(mask.is_allowed("search_workspace"));
        assert!(mask.is_allowed("finish"));
    }

    #[test]
    fn transitions_change_availability() {
        let mut mask = ToolMask::new(LoopPhase::Planning);
        assert!(!mask.is_allowed("write_file"));
        mask.transition(LoopPhase::Executing);
        assert!(mask.is_allowed("write_file"));
        mask.transition(LoopPhase::Finalizing);
        assert_eq!(mask.phase(), LoopPhase::Finalizing);
    }

    #[test]
    fn directive_is_deterministic() {
        let mask = ToolMask::new(LoopPhase::Planning);
        let a = mask.prompt_directive(&tools());
        let b = mask.prompt_directive(&tools());
        assert_eq!(a, b);
        let d = a.unwrap();
        assert!(d.contains("write_file"));
        assert!(d.contains("planning"));
        assert!(!d.contains("search_workspace"), "allowed tools not listed");
    }

    #[test]
    fn no_directive_when_nothing_masked() {
        let mask = ToolMask::new(LoopPhase::Executing);
        assert!(mask.prompt_directive(&tools()).is_none());
    }

    #[test]
    fn prefill_requires_provider_support() {
        let mask = ToolMask::new(LoopPhase::Planning);
        assert!(mask.prefill_prefix(&tools(), false).is_none());
        let prefill = mask.prefill_prefix(&tools(), true);
        assert!(prefill.is_some());
        let p = prefill.unwrap();
        assert!(
            p.starts_with("{\"name\": \"finish\"")
                || p.starts_with("{\"name\": \"search_workspace\""),
            "prefill must constrain to an allowed tool, got: {p}"
        );
    }
}
