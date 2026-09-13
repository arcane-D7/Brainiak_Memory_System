//! Token-budget compaction with protected sections (S77-005).
//!
//! When the context total estimate exceeds the budget, the oldest tool
//! outputs in Messages are summarized via a model call and replaced by
//! `CompactionMarker` entries. Protected (never compacted):
//! - Failures section,
//! - Todo section (attention recitation),
//! - the last `keep_last` messages.

use crate::context::{ContextBuilder, ContextMessage};
use brainiak_models::{ChatMessage, ChatRequest, ModelClient};
use serde::{Deserialize, Serialize};

/// brainiak.json → harness.compaction
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct CompactionConfig {
    pub enabled: bool,
    /// Token budget for the whole context.
    pub budget_tokens: u64,
    /// Number of recent messages never compacted.
    pub keep_last: usize,
}

impl Default for CompactionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            budget_tokens: 100_000, // overridden per model context × 0.8
            keep_last: 4,
        }
    }
}

/// Result of a compaction pass.
#[derive(Debug, Clone, Serialize)]
pub struct CompactionOutcome {
    pub messages_compacted: usize,
    pub tokens_saved: u64,
    pub performed: bool,
}

/// Maybe compact: returns the outcome (performed=false when under budget
/// or disabled).
pub async fn maybe_compact(
    ctx: &mut ContextBuilder,
    config: &CompactionConfig,
    model: Option<&dyn ModelClient>,
    model_id: &str,
) -> anyhow::Result<CompactionOutcome> {
    if !config.enabled {
        return Ok(CompactionOutcome {
            messages_compacted: 0,
            tokens_saved: 0,
            performed: false,
        });
    }
    let before = ctx.total_token_estimate();
    if before <= config.budget_tokens {
        return Ok(CompactionOutcome {
            messages_compacted: 0,
            tokens_saved: 0,
            performed: false,
        });
    }

    let messages = ctx.messages().to_vec();
    let total = messages.len();
    if total <= config.keep_last {
        return Ok(CompactionOutcome {
            messages_compacted: 0,
            tokens_saved: 0,
            performed: false,
        });
    }

    // Compactable prefix: everything except the protected tail. Tool
    // outputs (role=tool) are the primary target; assistant/user messages
    // are compacted too once beyond the tail (their content is preserved
    // in the session event log).
    let compactable_end = total - config.keep_last;
    let mut new_msgs: Vec<ContextMessage> = Vec::new();
    let mut compacted = 0usize;

    // Compact the oldest prefix into one marker (async, sequential).
    if compactable_end > 0 {
        let chunk: Vec<ContextMessage> = messages[..compactable_end].to_vec();
        let summary = match model {
            Some(m) => summarize_chunk(m, model_id, &chunk)
                .await
                .unwrap_or_else(|_| deterministic_summary(&chunk)),
            None => deterministic_summary(&chunk),
        };
        new_msgs.push(ContextMessage {
            role: "user".into(),
            content: summary,
            tool_call_id: None,
            tool_calls_json: None,
        });
        compacted += chunk.len();
    }

    for msg in &messages[compactable_end..] {
        new_msgs.push(msg.clone());
    }

    let tokens_saved = before.saturating_sub({
        ctx.set_messages(new_msgs);
        ctx.total_token_estimate()
    });

    Ok(CompactionOutcome {
        messages_compacted: compacted,
        tokens_saved,
        performed: compacted > 0,
    })
}

/// Model-based summary of a message chunk (async).
async fn summarize_chunk(
    model: &dyn ModelClient,
    model_id: &str,
    chunk: &[ContextMessage],
) -> anyhow::Result<String> {
    let content: String = chunk
        .iter()
        .map(|m| format!("{}: {}", m.role, truncate(&m.content, 300)))
        .collect::<Vec<_>>()
        .join("\n");
    let request = ChatRequest {
        model: model_id.to_string(),
        messages: vec![
            ChatMessage {
                role: "system".into(),
                content: "Summarize the following agent work so far in <=120 tokens. Preserve tool results, file paths, and errors verbatim where possible.".into(),
                tool_call_id: None,
                tool_calls: None,
            },
            ChatMessage {
                role: "user".into(),
                content,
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
    let resp = model.chat(request).await?;
    resp.content.ok_or_else(|| anyhow::anyhow!("empty summary"))
}

/// Deterministic fallback summary (no model): keeps the key facts.
fn deterministic_summary(chunk: &[ContextMessage]) -> String {
    let mut lines: Vec<String> = Vec::new();
    for m in chunk {
        if m.role == "tool" {
            // Preserve tool outputs (truncated) — errors and results matter.
            lines.push(truncate(&m.content, 150));
        }
    }
    format!(
        "[compaction marker: {} earlier messages summarized — tool outputs preserved: {}]",
        chunk.len(),
        if lines.is_empty() {
            "none".to_string()
        } else {
            lines.join(" | ")
        }
    )
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        // Audit F6: UTF-8-safe truncation.
        let mut end = max;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &s[..end])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::{Section, SectionContent};

    fn build_ctx(n_msgs: usize) -> ContextBuilder {
        let mut ctx = ContextBuilder::with_default_sections();
        ctx.set(
            Section::Failures,
            SectionContent::Facts(vec!["lesson: never write to /root".into()]),
        );
        ctx.set(
            Section::Todo,
            SectionContent::Text("1. fix build\n2. run tests".into()),
        );
        for i in 0..n_msgs {
            ctx.push_message(ContextMessage {
                role: "tool".into(),
                content: format!("tool output {i}: {}", "x".repeat(200)),
                tool_call_id: Some(format!("tc{i}")),
                tool_calls_json: None,
            });
        }
        ctx
    }

    #[tokio::test]
    async fn no_compaction_under_budget() {
        let mut ctx = build_ctx(4);
        let config = CompactionConfig {
            budget_tokens: 1_000_000,
            ..Default::default()
        };
        let outcome = maybe_compact(&mut ctx, &config, None, "m").await.unwrap();
        assert!(!outcome.performed);
    }

    #[tokio::test]
    async fn compacts_oldest_but_keeps_tail() {
        let mut ctx = build_ctx(20);
        let config = CompactionConfig {
            budget_tokens: 400, // far below the ~1000+ token context
            keep_last: 4,
            ..Default::default()
        };
        let outcome = maybe_compact(&mut ctx, &config, None, "m").await.unwrap();
        assert!(outcome.performed);
        assert_eq!(outcome.messages_compacted, 16);
        let msgs = ctx.messages();
        assert_eq!(msgs.len(), 5, "1 marker + 4 protected tail");
        // Tail preserved verbatim.
        assert!(msgs.last().unwrap().content.contains("tool output 19"));
    }

    #[tokio::test]
    async fn protected_sections_untouched() {
        let mut ctx = build_ctx(20);
        let config = CompactionConfig {
            budget_tokens: 400,
            keep_last: 4,
            ..Default::default()
        };
        maybe_compact(&mut ctx, &config, None, "m").await.unwrap();
        match ctx.section_content(Section::Failures) {
            Some(SectionContent::Facts(f)) => {
                assert_eq!(f.len(), 1);
                assert!(f[0].contains("never write to /root"));
            }
            other => panic!("failures section changed: {other:?}"),
        }
        match ctx.section_content(Section::Todo) {
            Some(SectionContent::Text(t)) => assert!(t.contains("fix build")),
            other => panic!("todo section changed: {other:?}"),
        }
    }

    #[tokio::test]
    async fn disabled_config_noop() {
        let mut ctx = build_ctx(20);
        let config = CompactionConfig {
            enabled: false,
            budget_tokens: 10,
            ..Default::default()
        };
        let outcome = maybe_compact(&mut ctx, &config, None, "m").await.unwrap();
        assert!(!outcome.performed);
        assert_eq!(ctx.messages().len(), 20);
    }
}
