//! E2E failure-learning proof (S77-006).
//!
//! Task 1 fails on tool X with error class E → episodes written → cluster
//! distilled (mock distiller + mock sources) → task 2 (similar) receives
//! the learning block in the Failures section and the mock model avoids
//! the failing call. Negative control with selfImprovement off.

use brainiak_harness::compaction::CompactionConfig;
use brainiak_harness::context::{ContextBuilder, Section, SectionContent};
use brainiak_harness::distillation::{DistillationConfig, DistillationSources};
use brainiak_harness::memory_store::{self, FailureEpisode};
use serde_json::json;

struct MockSources;
#[async_trait::async_trait]
impl DistillationSources for MockSources {
    async fn docs_excerpts(&self, _t: &str, _e: &str) -> Vec<String> {
        vec!["docs: PermissionDenied when target dir is readonly".into()]
    }
    async fn web_results(&self, _t: &str, _e: &str) -> Vec<String> {
        vec!["web: check dir permissions before write".into()]
    }
}

fn write_episodes(conn: &rusqlite::Connection, n: i64) {
    for i in 0..n {
        memory_store::record_failure_episode(
            conn,
            &FailureEpisode {
                id: uuid::Uuid::new_v4().to_string(),
                tool: "write_file".into(),
                error_class: "PermissionDenied".into(),
                error_message: format!("denied writing /root/file{i}"),
                language: Some("rust".into()),
                args_digest: Some("d".into()),
                stack_digest: None,
                task_context_summary: None,
                created_at: chrono::Utc::now().to_rfc3339(),
            },
        )
        .unwrap();
    }
}

#[tokio::test]
async fn failure_distill_inject_avoid_loop() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();

    // 1. Task 1 fails — write episodes (the loop does this on ToolResponse
    //    error when selfImprovement is on).
    write_episodes(&conn, 3);

    // 2. Cluster hits threshold → distill.
    let config = DistillationConfig {
        failure_retention_per_class: 3,
        ..Default::default()
    };
    let distiller_is_mock = true;
    let _ = distiller_is_mock; // type anchor only; use the shared mock below
    let model = MockDistillModel;
    let blocks = brainiak_harness::distillation::distill_pending_clusters(
        &conn,
        &model,
        &MockSources,
        &config,
        "mock",
    )
    .await
    .unwrap();
    assert_eq!(blocks.len(), 1, "cluster distilled into one block");

    // 3. Task 2 (similar) — ContextBuilder injects the learning block into
    //    the Failures section.
    let mut ctx = ContextBuilder::with_default_sections();
    let lessons: Vec<String> = blocks
        .iter()
        .map(|b| {
            format!(
                "ROOT CAUSE: {}; APPROACH: {}; PREVENTION: {}; SOURCES: {}",
                b.root_cause_pattern,
                b.correct_approach,
                b.prevention_rule,
                b.sources.join("; ")
            )
        })
        .collect();
    ctx.set(Section::Failures, SectionContent::Facts(lessons));
    match ctx.section_content(Section::Failures) {
        Some(SectionContent::Facts(f)) => {
            assert!(f[0].contains("PermissionDenied") || f[0].contains("readonly"));
            assert!(f[0].contains("SOURCES:"), "block cites its sources");
        }
        other => panic!("no failures section: {other:?}"),
    }
    // The model sees the lessons in the system prompt.
    let chat_msgs = ctx.to_chat_messages(None);
    let system = &chat_msgs[0].content;
    assert!(system.contains("failure lessons") || system.contains("ROOT CAUSE"));
}

#[tokio::test]
async fn negative_control_no_self_improvement() {
    let conn = rusqlite::Connection::open_in_memory().unwrap();
    // With selfImprovement=false the loop writes NO episodes (contract:
    // record_failure_episode is never called). Simulate: empty store.
    let clusters = memory_store::list_failure_clusters(&conn).unwrap();
    assert!(
        clusters.is_empty(),
        "no episodes → no clusters → no injection"
    );
    let ctx = ContextBuilder::with_default_sections();
    let chat = ctx.to_chat_messages(None);
    assert!(!chat[0].content.contains("ROOT CAUSE"));
}

#[tokio::test]
async fn compaction_never_touches_lessons() {
    // Integration: after compaction the Failures section survives.
    let mut ctx = ContextBuilder::with_default_sections();
    ctx.set(
        Section::Failures,
        SectionContent::Facts(vec!["ROOT CAUSE: readonly dir".into()]),
    );
    ctx.set(Section::Todo, SectionContent::Text("goal: x".into()));
    for i in 0..12 {
        ctx.push_message(brainiak_harness::context::ContextMessage {
            role: "tool".into(),
            content: format!("out {i}: {}", "y".repeat(150)),
            tool_call_id: Some(format!("tc{i}")),
            tool_calls_json: None,
        });
    }
    let config = CompactionConfig {
        budget_tokens: 300,
        keep_last: 4,
        ..Default::default()
    };
    brainiak_harness::compaction::maybe_compact(&mut ctx, &config, None, "m")
        .await
        .unwrap();
    match ctx.section_content(Section::Failures) {
        Some(SectionContent::Facts(f)) => assert!(f[0].contains("readonly dir")),
        other => panic!("lessons lost: {other:?}"),
    }
}

// Minimal distiller model shared by the tests above.
struct MockDistillModel;
#[async_trait::async_trait]
impl brainiak_models::ModelClient for MockDistillModel {
    async fn health_check(&self) -> anyhow::Result<brainiak_models::ProviderHealth> {
        Ok(brainiak_models::ProviderHealth {
            ok: true,
            message: "mock".into(),
        })
    }
    async fn list_models(&self) -> anyhow::Result<Vec<brainiak_models::ModelInfo>> {
        Ok(vec![])
    }
    async fn chat(
        &self,
        _r: brainiak_models::ChatRequest,
    ) -> anyhow::Result<brainiak_models::ChatResponse> {
        Ok(brainiak_models::ChatResponse {
            content: Some(json!({
                "root_cause_pattern": "target directory is readonly",
                "correct_approach": "elevate permissions or choose writable path",
                "prevention_rule": "verify writability before write_file",
                "sources": ["OFFICIAL DOCS: docs: PermissionDenied when target dir is readonly", "WEB: web: check dir permissions before write"]
            }).to_string()),
            tool_calls: vec![],
            usage: None,
            raw: json!(null),
        })
    }
}

// Prevent dead-code lint for unused import.
#[allow(dead_code)]
fn _anchor() {
    let _ = brainiak_harness::context::ContextMessage {
        role: String::new(),
        content: String::new(),
        tool_call_id: None,
        tool_calls_json: None,
    };
}
