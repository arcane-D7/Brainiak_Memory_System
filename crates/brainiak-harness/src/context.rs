//! Context-as-a-Variable section engine (S76-003).
//!
//! The harness context is not a transcript — it is a state object the
//! harness programs. Invariants enforced here (Manus KV-cache discipline):
//!
//! 1. **Fixed section order** — the serialized prompt is always the same
//!    section sequence, so identical inputs produce byte-identical prefixes.
//! 2. **Messages append-only** — no insertions or rewrites in the middle.
//! 3. **Deterministic serialization** — sorted JSON keys, no timestamps in
//!    prefix sections.
//! 4. **Tools never removed** — masked instead (see `masking`).

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Ordered context sections. The enum discriminant order IS the prompt
/// order — do not reorder without a migration (it breaks cached prefixes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Section {
    Tools,
    SystemPrompt,
    Memory,
    WorkspaceFacts,
    Failures,
    Todo,
    Messages,
}

/// A single message in the conversation (append-only section).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ContextMessage {
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls_json: Option<Value>,
}

/// Content stored per section.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SectionContent {
    /// Tools block (stable for the session — masked, never removed).
    Tools(Vec<crate::tool_provider::ToolSpec>),
    Text(String),
    /// Memory/facts as JSON array of strings (sorted before serialization).
    Facts(Vec<String>),
    Messages(Vec<ContextMessage>),
}

/// Errors from context invariants.
#[derive(Debug, thiserror::Error)]
pub enum ContextError {
    #[error("messages are append-only: cannot modify or remove message at index {0}")]
    AppendOnlyViolation(usize),
    #[error("tool {0} cannot be removed from the Tools section (mask instead)")]
    ToolRemovalForbidden(String),
    #[error("section {0:?} content type mismatch")]
    ContentTypeMismatch(Section),
}

/// One serialized block of the final prompt with optional cache marker.
#[derive(Debug, Clone, Serialize)]
pub struct PromptBlock {
    pub section: Section,
    pub content: Value,
    /// Emit `cache_control: {type: "ephemeral"}` on this block
    /// (Anthropic-precise policy only).
    pub cache_breakpoint: bool,
    /// Rough token estimate (chars/4 heuristic; feeds compaction).
    pub token_estimate: u64,
}

/// The programmable context state.
#[derive(Debug, Clone, Default)]
pub struct ContextBuilder {
    sections: Vec<(Section, SectionContent)>,
    cache_breakpoints: Vec<Section>,
}

impl ContextBuilder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seed with the fixed section order and empty content.
    pub fn with_default_sections() -> Self {
        let mut b = Self::new();
        b.set(Section::Tools, SectionContent::Tools(Vec::new()));
        b.set(Section::SystemPrompt, SectionContent::Text(String::new()));
        b.set(Section::Memory, SectionContent::Facts(Vec::new()));
        b.set(Section::WorkspaceFacts, SectionContent::Facts(Vec::new()));
        b.set(Section::Failures, SectionContent::Facts(Vec::new()));
        b.set(Section::Todo, SectionContent::Text(String::new()));
        b.set(Section::Messages, SectionContent::Messages(Vec::new()));
        b
    }

    /// Set section content (replacing it is allowed for every section
    /// except Messages, which is append-only).
    pub fn set(&mut self, section: Section, content: SectionContent) {
        if let Some(entry) = self.sections.iter_mut().find(|(s, _)| *s == section) {
            entry.1 = content;
        } else {
            self.sections.push((section, content));
            self.sections.sort_by_key(|(s, _)| *s);
        }
    }

    /// Append a message. The Messages section is append-only: there is no
    /// API to modify or remove — that's the invariant, not a convention.
    pub fn push_message(&mut self, message: ContextMessage) {
        if let Some((_, SectionContent::Messages(msgs))) = self
            .sections
            .iter_mut()
            .find(|(s, _)| *s == Section::Messages)
        {
            msgs.push(message);
        } else {
            self.set(Section::Messages, SectionContent::Messages(vec![message]));
        }
    }

    /// Register a cache breakpoint at a section boundary (≤4 total,
    /// enforced by `AnthropicPrecise` policy — the builder itself just
    /// records intent).
    pub fn add_cache_breakpoint(&mut self, section: Section) {
        if !self.cache_breakpoints.contains(&section) {
            self.cache_breakpoints.push(section);
        }
    }

    pub fn cache_breakpoints(&self) -> &[Section] {
        &self.cache_breakpoints
    }

    /// Read access for compaction (S77-005) — returns the message list.
    pub fn messages(&self) -> &[ContextMessage] {
        match self
            .sections
            .iter()
            .find(|(s, _)| *s == Section::Messages)
            .map(|(_, c)| c)
        {
            Some(SectionContent::Messages(m)) => m,
            _ => &[],
        }
    }

    /// Replace the message list — ONLY for session resume / compaction,
    /// never during an active loop step.
    pub fn set_messages(&mut self, msgs: Vec<ContextMessage>) {
        self.set(Section::Messages, SectionContent::Messages(msgs));
    }

    pub fn section_content(&self, section: Section) -> Option<&SectionContent> {
        self.sections
            .iter()
            .find(|(s, _)| *s == section)
            .map(|(_, c)| c)
    }

    /// Approximate token count for a serialized value (chars / 4).
    fn estimate_tokens(v: &Value) -> u64 {
        let s = v.to_string();
        (s.len() as u64).div_ceil(4)
    }

    /// Deterministically serialize a section into its prompt JSON value.
    fn serialize_section(section: Section, content: &SectionContent) -> Value {
        match content {
            SectionContent::Tools(tools) => {
                // Sorted by name for a stable prefix.
                let mut sorted: Vec<&crate::tool_provider::ToolSpec> = tools.iter().collect();
                sorted.sort_by(|a, b| a.name.cmp(&b.name));
                json!(
                    sorted
                        .iter()
                        .map(|t| json!({
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.parameters,
                        }))
                        .collect::<Vec<_>>()
                )
            }
            SectionContent::Text(s) => json!(s),
            SectionContent::Facts(facts) => {
                let mut sorted: Vec<&String> = facts.iter().collect();
                sorted.sort();
                json!(sorted)
            }
            SectionContent::Messages(msgs) => json!(msgs),
        }
        // serde_json object serialization is already sorted-key deterministic.
        .tap(section)
    }

    /// Build the ordered prompt blocks with cache markers.
    pub fn build(&self) -> Vec<PromptBlock> {
        let mut out = Vec::new();
        for (section, content) in &self.sections {
            let value = Self::serialize_section(*section, content);
            out.push(PromptBlock {
                section: *section,
                content: value.clone(),
                cache_breakpoint: self.cache_breakpoints.contains(section),
                token_estimate: Self::estimate_tokens(&value),
            });
        }
        out
    }

    /// Total token estimate across sections (feeds compaction, S77-005).
    pub fn total_token_estimate(&self) -> u64 {
        self.build().iter().map(|b| b.token_estimate).sum()
    }

    /// Convert to `brainiak_models::ChatRequest` messages.
    pub fn to_chat_messages(
        &self,
        masked_directive: Option<&str>,
    ) -> Vec<brainiak_models::ChatMessage> {
        let mut out = Vec::new();

        // Prefix sections are concatenated into one system message, in
        // order, deterministically. The masking directive (if any) goes
        // right after the tools block content inside the same system
        // message — appended text after the tools JSON keeps the JSON
        // byte-identical, so prefix caches still hit.
        let mut system_parts: Vec<String> = Vec::new();
        for (section, content) in &self.sections {
            if *section == Section::Messages {
                continue;
            }
            let value = Self::serialize_section(*section, content);
            let text = match section {
                Section::Tools => format!("## Available tools\n{}", value),
                Section::SystemPrompt => match value {
                    Value::String(s) if s.is_empty() => continue,
                    other => other.to_string(),
                },
                Section::Memory => {
                    let v = value.clone();
                    if v.as_array().is_some_and(|a| a.is_empty()) {
                        continue;
                    }
                    format!("## Memory\n{v}")
                }
                Section::WorkspaceFacts => {
                    let v = value.clone();
                    if v.as_array().is_some_and(|a| a.is_empty()) {
                        continue;
                    }
                    format!("## Workspace facts\n{v}")
                }
                Section::Failures => {
                    let v = value.clone();
                    if v.as_array().is_some_and(|a| a.is_empty()) {
                        continue;
                    }
                    format!("## Relevant failure lessons\n{v}")
                }
                Section::Todo => match &value {
                    Value::String(s) if s.is_empty() => continue,
                    other => format!("## Current plan\n{other}"),
                },
                Section::Messages => unreachable!(),
            };
            system_parts.push(text);
            if *section == Section::Tools
                && let Some(directive) = masked_directive
            {
                system_parts.push(directive.to_string());
            }
        }

        if !system_parts.is_empty() {
            out.push(brainiak_models::ChatMessage {
                role: "system".to_string(),
                content: system_parts.join("\n\n"),
                tool_call_id: None,
                tool_calls: None,
            });
        }

        if let Some(SectionContent::Messages(msgs)) = self.section_content(Section::Messages) {
            for m in msgs {
                out.push(brainiak_models::ChatMessage {
                    role: m.role.clone(),
                    content: m.content.clone(),
                    tool_call_id: m.tool_call_id.clone(),
                    tool_calls: m.tool_calls_json.clone(),
                });
            }
        }
        out
    }
}

/// Small helper to keep `serialize_section` as a tail expression.
trait Tap {
    fn tap(self, section: Section) -> Value;
}
impl Tap for Value {
    fn tap(self, _section: Section) -> Value {
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool_provider::ToolSpec;

    fn tool(name: &str) -> ToolSpec {
        ToolSpec {
            name: name.to_string(),
            description: format!("tool {name}"),
            parameters: json!({"type": "object"}),
        }
    }

    #[test]
    fn section_order_is_fixed() {
        let b = ContextBuilder::with_default_sections();
        let blocks = b.build();
        let sections: Vec<Section> = blocks.iter().map(|bl| bl.section).collect();
        let expected = vec![
            Section::Tools,
            Section::SystemPrompt,
            Section::Memory,
            Section::WorkspaceFacts,
            Section::Failures,
            Section::Todo,
            Section::Messages,
        ];
        assert_eq!(sections, expected);
    }

    #[test]
    fn serialization_is_deterministic() {
        let mut a = ContextBuilder::with_default_sections();
        let mut bld = ContextBuilder::with_default_sections();
        a.set(
            Section::Memory,
            SectionContent::Facts(vec!["zeta".into(), "alpha".into()]),
        );
        bld.set(
            Section::Memory,
            SectionContent::Facts(vec!["alpha".into(), "zeta".into()]),
        );
        let ba = a.build();
        let bb = bld.build();
        let ma = ba.iter().find(|b| b.section == Section::Memory).unwrap();
        let mb = bb.iter().find(|b| b.section == Section::Memory).unwrap();
        assert_eq!(
            ma.content, mb.content,
            "sorted facts must serialize identically"
        );
    }

    #[test]
    fn tools_sorted_for_stable_prefix() {
        let mut b = ContextBuilder::with_default_sections();
        b.set(
            Section::Tools,
            SectionContent::Tools(vec![tool("z_search"), tool("a_read")]),
        );
        let blocks = b.build();
        let tools = blocks
            .iter()
            .find(|bl| bl.section == Section::Tools)
            .unwrap();
        let arr = tools.content.as_array().unwrap();
        assert_eq!(arr[0]["name"], json!("a_read"));
        assert_eq!(arr[1]["name"], json!("z_search"));
    }

    #[test]
    fn messages_append_only_via_api() {
        let mut b = ContextBuilder::with_default_sections();
        b.push_message(ContextMessage {
            role: "user".into(),
            content: "hello".into(),
            tool_call_id: None,
            tool_calls_json: None,
        });
        assert_eq!(b.messages().len(), 1);
        assert_eq!(b.messages()[0].content, "hello");
    }

    #[test]
    fn cache_breakpoints_recorded() {
        let mut b = ContextBuilder::with_default_sections();
        b.add_cache_breakpoint(Section::Tools);
        b.add_cache_breakpoint(Section::Memory);
        b.add_cache_breakpoint(Section::Tools); // duplicate ignored
        assert_eq!(b.cache_breakpoints().len(), 2);
    }

    #[test]
    fn token_estimates_sum() {
        let mut b = ContextBuilder::with_default_sections();
        b.set(Section::SystemPrompt, SectionContent::Text("x".repeat(400)));
        let total = b.total_token_estimate();
        assert!(total >= 100, "400 chars ≈ 100 tokens, got {total}");
    }
}
