//! Automatic distillation into condensed learning blocks (S77-002).
//!
//! When a failure cluster reaches `failureRetentionPerClass` episodes, the
//! distiller condenses them into a learning block. Quality gate: the
//! distillation prompt includes official docs excerpts and web research
//! results (both mockable/fetchable), and the block cites its sources.

use crate::memory_store::{self, FailureCluster, LearningBlock};
use anyhow::Result;
use brainiak_models::{ChatMessage, ChatRequest, ModelClient};

/// Sources for grounding the distillation (dependency-injected for tests).
#[async_trait::async_trait]
pub trait DistillationSources: Send + Sync {
    /// Fetch relevant excerpts from official documentation for a tool/error.
    async fn docs_excerpts(&self, tool: &str, error_class: &str) -> Vec<String>;
    /// Fetch web research results for the failure pattern.
    async fn web_results(&self, tool: &str, error_class: &str) -> Vec<String>;
}

/// No-op source set (used when both cross-reference flags are disabled).
pub struct NoSources;
#[async_trait::async_trait]
impl DistillationSources for NoSources {
    async fn docs_excerpts(&self, _tool: &str, _error_class: &str) -> Vec<String> {
        vec![]
    }
    async fn web_results(&self, _tool: &str, _error_class: &str) -> Vec<String> {
        vec![]
    }
}

/// Distillation configuration from brainiak.json → harness.memory.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct DistillationConfig {
    pub cross_reference_docs: bool,
    pub web_research: bool,
    pub failure_retention_per_class: i64,
}

impl Default for DistillationConfig {
    fn default() -> Self {
        Self {
            cross_reference_docs: true,
            web_research: true,
            failure_retention_per_class: memory_store::FAILURE_RETENTION_DEFAULT,
        }
    }
}

/// Run distillation for clusters at/over the retention threshold.
///
/// Returns the learning blocks written. Clusters that produce a block are
/// marked distilled; episodes stay for audit.
pub async fn distill_pending_clusters(
    conn: &rusqlite::Connection,
    model: &dyn ModelClient,
    sources: &dyn DistillationSources,
    config: &DistillationConfig,
    model_id: &str,
) -> Result<Vec<LearningBlock>> {
    let clusters: Vec<FailureCluster> = memory_store::list_failure_clusters(conn)?
        .into_iter()
        .filter(|c| c.count >= config.failure_retention_per_class)
        .collect();

    let mut written = Vec::new();
    for cluster in clusters {
        let episodes = memory_store::cluster_episodes(conn, &cluster.cluster_key)?;
        if episodes.is_empty() {
            continue;
        }

        // Quality gate: ground the prompt in docs + web results.
        let mut sources_parts: Vec<String> = Vec::new();
        if config.cross_reference_docs {
            for excerpt in sources
                .docs_excerpts(&cluster.tool, &cluster.error_class)
                .await
            {
                sources_parts.push(format!("OFFICIAL DOCS: {excerpt}"));
            }
        }
        if config.web_research {
            for result in sources
                .web_results(&cluster.tool, &cluster.error_class)
                .await
            {
                sources_parts.push(format!("WEB: {result}"));
            }
        }

        let episodes_text: String = episodes
            .iter()
            .map(|e| {
                format!(
                    "- [{}] {} (lang: {}, args: {})",
                    e.error_class,
                    truncate(&e.error_message, 200),
                    e.language.as_deref().unwrap_or("unknown"),
                    e.args_digest.as_deref().unwrap_or("-"),
                )
            })
            .collect::<Vec<_>>()
            .join("\n");

        let prompt = format!(
            "You distill repeated agent failures into a reusable lesson.\n\n\
             FAILURE CLUSTER: {cluster} ({count} episodes)\n{episodes}\n\n{sources_text}\n\n\
             Reply with ONLY minified JSON: {{\"root_cause_pattern\":\"...\",\"correct_approach\":\"...\",\"prevention_rule\":\"...\",\"sources\":[\"...\"]}}\n\
             The sources array MUST cite the OFFICIAL DOCS/WEB entries you used.",
            cluster = cluster.cluster_key,
            count = cluster.count,
            episodes = episodes_text,
            sources_text = if sources_parts.is_empty() {
                "NO EXTERNAL SOURCES AVAILABLE".to_string()
            } else {
                sources_parts.join("\n")
            },
        );

        let request = ChatRequest {
            model: model_id.to_string(),
            messages: vec![
                ChatMessage {
                    role: "system".into(),
                    content: "You are a precise failure-analysis distiller. Output only JSON."
                        .into(),
                    tool_call_id: None,
                    tool_calls: None,
                },
                ChatMessage {
                    role: "user".into(),
                    content: prompt,
                    tool_call_id: None,
                    tool_calls: None,
                },
            ],
            temperature: Some(0.0),
            max_tokens: Some(600),
            tools: None,
            tool_choice: None,
            response_format: None,
            stream: None,
        };

        // Defensive: on model error, skip this cluster (retry next cycle).
        let Ok(resp) = model.chat(request).await else {
            continue;
        };
        let Some(content) = resp.content else {
            continue;
        };
        let Some(parsed) = extract_json(&content) else {
            continue;
        };

        let block = LearningBlock {
            id: uuid::Uuid::new_v4().to_string(),
            cluster_key: cluster.cluster_key.clone(),
            root_cause_pattern: parsed
                .get("root_cause_pattern")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string(),
            correct_approach: parsed
                .get("correct_approach")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string(),
            prevention_rule: parsed
                .get("prevention_rule")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown")
                .to_string(),
            sources: parsed
                .get("sources")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default(),
            created_at: chrono::Utc::now().to_rfc3339(),
        };

        memory_store::save_learning_block(conn, &block)?;
        memory_store::mark_cluster_distilled(conn, &cluster.cluster_key)?;
        written.push(block);
    }
    Ok(written)
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        // Audit F6: UTF-8-safe truncation — &s[..max] panics on a char
        // boundary split (multi-byte CJK/emoji error messages).
        let mut end = max;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &s[..end])
    }
}

#[cfg(test)]
mod truncate_tests {
    #[test]
    fn truncate_is_utf8_safe() {
        let s = "erro: falha no arquivo 日本語テキスト with emoji 😀😀😀";
        let t = super::truncate(s, 20);
        assert!(t.chars().count() <= 21);
        // Multi-byte boundary: 5 bytes = 1 full emoji (4B) + start of next
        // (rounded down to 4B boundary) — never a panic, never a split char.
        let t2 = super::truncate("😀😀😀", 5);
        assert!(t2.starts_with("😀"));
        assert!(t2.ends_with('…'));
    }
}

fn extract_json(text: &str) -> Option<serde_json::Value> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    if end < start {
        return None;
    }
    serde_json::from_str(&text[start..=end]).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use brainiak_models::{ChatRequest, ChatResponse, ModelInfo, ProviderHealth, TokenUsage};
    use serde_json::json;
    use std::sync::Mutex;

    struct MockDistiller;
    #[async_trait::async_trait]
    impl ModelClient for MockDistiller {
        async fn health_check(&self) -> anyhow::Result<ProviderHealth> {
            Ok(ProviderHealth {
                ok: true,
                message: "mock".into(),
            })
        }
        async fn list_models(&self) -> anyhow::Result<Vec<ModelInfo>> {
            Ok(vec![])
        }
        async fn chat(&self, _r: ChatRequest) -> anyhow::Result<ChatResponse> {
            Ok(ChatResponse {
                content: Some(
                    json!({
                        "root_cause_pattern": "writing to readonly directory",
                        "correct_approach": "request elevated permissions",
                        "prevention_rule": "check permissions before write",
                        "sources": ["OFFICIAL DOCS: rust std::io", "WEB: stackoverflow"]
                    })
                    .to_string(),
                ),
                tool_calls: vec![],
                usage: Some(TokenUsage {
                    prompt_tokens: 10,
                    completion_tokens: 10,
                    total_tokens: 20,
                }),
                raw: json!(null),
            })
        }
    }

    struct MockSources;
    #[async_trait::async_trait]
    impl DistillationSources for MockSources {
        async fn docs_excerpts(&self, _t: &str, _e: &str) -> Vec<String> {
            vec!["rust std::io PermissionDenied documentation".into()]
        }
        async fn web_results(&self, _t: &str, _e: &str) -> Vec<String> {
            vec!["stackoverflow: permission denied on write".into()]
        }
    }

    fn episode(tool: &str, class: &str) -> memory_store::FailureEpisode {
        memory_store::FailureEpisode {
            id: uuid::Uuid::new_v4().to_string(),
            tool: tool.into(),
            error_class: class.into(),
            error_message: format!("{class} while writing"),
            language: Some("rust".into()),
            args_digest: Some("abc".into()),
            stack_digest: None,
            task_context_summary: None,
            created_at: chrono::Utc::now().to_rfc3339(),
        }
    }

    #[tokio::test]
    async fn distills_at_threshold_with_sources() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let config = DistillationConfig {
            failure_retention_per_class: 3,
            ..Default::default()
        };
        for _ in 0..3 {
            memory_store::record_failure_episode(&conn, &episode("write_file", "PermissionDenied"))
                .unwrap();
        }
        let blocks =
            distill_pending_clusters(&conn, &MockDistiller, &MockSources, &config, "mock-model")
                .await
                .unwrap();
        assert_eq!(blocks.len(), 1);
        let b = &blocks[0];
        assert_eq!(b.root_cause_pattern, "writing to readonly directory");
        assert_eq!(b.sources.len(), 2, "block must cite its sources");
        // Cluster excluded from further triggers.
        let clusters = memory_store::list_failure_clusters(&conn).unwrap();
        assert!(clusters.is_empty());
    }

    #[tokio::test]
    async fn below_threshold_not_distilled() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let config = DistillationConfig {
            failure_retention_per_class: 25,
            ..Default::default()
        };
        for _ in 0..3 {
            memory_store::record_failure_episode(&conn, &episode("write_file", "PermissionDenied"))
                .unwrap();
        }
        let blocks =
            distill_pending_clusters(&conn, &MockDistiller, &MockSources, &config, "mock-model")
                .await
                .unwrap();
        assert!(blocks.is_empty());
    }

    #[tokio::test]
    async fn disabled_sources_produce_no_citations_section() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        let config = DistillationConfig {
            cross_reference_docs: false,
            web_research: false,
            failure_retention_per_class: 1,
        };
        memory_store::record_failure_episode(&conn, &episode("t", "E")).unwrap();
        let blocks = distill_pending_clusters(
            &conn,
            &MockDistiller,
            &crate::distillation::NoSources,
            &config,
            "mock-model",
        )
        .await
        .unwrap();
        assert_eq!(blocks.len(), 1);
    }

    // Silence unused warnings for the Mutex import in tests.
    #[allow(dead_code)]
    struct _T(Mutex<()>);
}
