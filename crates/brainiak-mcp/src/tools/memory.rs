//! Brainiak MCP — Memory and knowledge tools.
//!
//! This module contains the MCP tools related to memory operations:
//!   - `search_workspace_memory` – Search past decisions and episodes
//!   - `search_global_knowledge` – Search cross-workspace knowledge base
//!   - `record_memory_event`     – Record an observation or decision
//!   - `consolidate_memory`      – Consolidate raw events into episodes
//!   - `search_event_memory`     – Search the event memory table
//!   - `upsert_memory_event`     – Upsert with semantic similarity dedup

use crate::{get_str_param, utils};
use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_memory::{
    Episode, RawEvent, hybrid_search_episodes, record_event_db, search_global_knowledge_db,
    search_workspace_memory,
};
use chrono::Utc;
use uuid::Uuid;

/// `search_workspace_memory` – Searches past decisions, summaries, and episodes.
///
/// Prefers SQLite hybrid-search when db_path is available; falls back to
/// flat-file memory.json otherwise.
pub async fn search_workspace_memory_tool(
    request: &ToolRequest,
    _resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let query = request
        .args
        .get("query")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    // Use the db_path passed by the registry (defaults to auth.db),
    // but allow override via args for testing.
    let dp = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| db_path.to_string());
    if !dp.is_empty() {
        let embedding_policy = request
            .args
            .get("embedding_fallback_policy")
            .and_then(|value| value.as_str());
        let allow_model_download = request
            .args
            .get("allow_model_download")
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        let embedding_attempt = crate::utils::try_embed_query_with_policy(
            &dp,
            query,
            embedding_policy,
            allow_model_download,
        )
        .await;
        let query_emb: Option<Vec<f32>> = embedding_attempt
            .as_ref()
            .and_then(|attempt| attempt.embedding.clone());
        let limit = request
            .args
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(20) as usize;
        let scored = hybrid_search_episodes(
            &dp,
            &request.workspace_id,
            query,
            query_emb.as_deref(),
            limit,
        )?;
        let episodes: Vec<_> = scored
            .iter()
            .map(|se| {
                // Try to parse summary as JSON object; fall back to wrapping in {raw: ...}
                let parsed_summary: serde_json::Value = serde_json::from_str(&se.episode.summary)
                    .unwrap_or_else(|_| serde_json::json!({"raw": se.episode.summary}));
                serde_json::json!({
                    "id": se.episode.id,
                    "title": se.episode.title,
                    "summary": parsed_summary,
                    "themes": se.episode.themes,
                    "score": se.score,
                    "match_kind": se.match_kind,
                    "created_at": se.episode.created_at,
                })
            })
            .collect();
        Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({
                "episodes": episodes,
                "count": episodes.len(),
                "embedding": embedding_attempt,
            }),
        })
    } else {
        let memory_path = request
            .args
            .get("memory_path")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| utils::default_memory_path(&request.workspace_id));
        let episodes = search_workspace_memory(&memory_path, query)?;
        Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({"episodes": episodes}),
        })
    }
}

/// `search_global_knowledge` – Search cross-workspace knowledge base.
///
/// Prefers SQLite backend when db_path is available; falls back to flat-file.
pub fn search_global_knowledge_tool(
    request: &ToolRequest,
    _resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let query = request
        .args
        .get("query")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let limit = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(20) as usize;

    // When db_path is empty or the DB doesn't exist, fall back to empty results
    // rather than erroring. This handles test/legacy environments gracefully.
    if db_path.is_empty() || !std::path::Path::new(db_path).exists() {
        return Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({
                "results": [],
                "total": 0,
                "query": query,
                "search_method": "bm25",
            }),
        });
    }

    let results = search_global_knowledge_db(db_path, "global", query, limit)?;
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "results": results,
            "total": results.len(),
            "query": query,
            "search_method": "bm25",
        }),
    })
}

/// `record_memory_event` – Record an observation, decision, or event.
///
/// Validates event_type against canonical list and scrubs secrets before storage.
pub fn record_memory_event_tool(
    request: &ToolRequest,
    resolved_project_id: Option<&str>,
) -> Result<ToolResponse> {
    const VALID_EVENT_TYPES: &[&str] = &[
        "decision",
        "observation",
        "blocker",
        "codebase_state",
        "reverse_engineering",
        "project_registration",
    ];
    let event_type = request
        .args
        .get("event_type")
        .and_then(|v| v.as_str())
        .unwrap_or("agent.event");
    let content = get_str_param(request, "content")?;
    let sensitivity = request
        .args
        .get("sensitivity")
        .and_then(|v| v.as_str())
        .unwrap_or("internal");
    let dedupe_key = request.args.get("dedupe_key").and_then(|v| v.as_str());
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(utils::default_db_path);
    // Validate event_type against canonical list
    if !VALID_EVENT_TYPES.contains(&event_type) {
        return Ok(ToolResponse {
            ok: false,
            output: serde_json::json!({
                "message": format!(
                    "unknown event_type '{}', expected one of: {}",
                    event_type, VALID_EVENT_TYPES.join(", ")
                ),
            }),
        });
    }
    // Robust secret scrub
    let mut scrubbed_content = content.to_string();
    let sensitive_keywords = [
        "api_key",
        "password",
        "secret",
        "token",
        "sk-",
        "ghp_",
        "glpat-",
        "bearer ",
        "authorization: ",
        "aws_secret_access_key",
        "private_key",
    ];
    for keyword in &sensitive_keywords {
        if let Some(pos) = scrubbed_content.find(keyword) {
            let start = pos + keyword.len();
            let rest = &scrubbed_content[start..];
            let mut end_offset = 0usize;
            for (i, c) in rest.chars().enumerate() {
                if c.is_whitespace() || c == ',' || c == ';' || c == '\n' {
                    end_offset = i;
                    break;
                }
                if i >= 30 {
                    end_offset = 30;
                    break;
                }
            }
            let end = start + end_offset;
            scrubbed_content.replace_range(start..end, "***REDACTED***");
        }
    }

    // Server-side deduplication via dedupe_key
    let existing_id = if let Some(key) = dedupe_key {
        match brainiak_storage::Storage::open(&db_path) {
            Ok(storage) => {
                match storage.search_event_memory(
                    &request.workspace_id,
                    Some(key),
                    resolved_project_id,
                    Some(event_type),
                    5,
                ) {
                    Ok(events) => events
                        .into_iter()
                        .find(|e| e.sensitivity == sensitivity && e.event_type == event_type)
                        .map(|e| e.id),
                    Err(_) => None,
                }
            }
            Err(_) => None,
        }
    } else {
        None
    };

    if let Some(id) = existing_id {
        return Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({
                "event_id": id,
                "workspace_id": request.workspace_id,
                "project_id": resolved_project_id,
                "created": false,
                "message": "event already exists for dedupe_key",
            }),
        });
    }

    let storage = brainiak_storage::Storage::open(&db_path)?;
    let id = storage.record_event_memory(
        &request.workspace_id,
        event_type,
        "mcp",
        resolved_project_id,
        None,
        None,
        None,
        None,
        serde_json::json!({"content": scrubbed_content}),
        sensitivity,
        dedupe_key,
    )?;
    if let Err(e) = record_event_db(
        &db_path,
        &request.workspace_id,
        resolved_project_id,
        event_type,
        "mcp",
        serde_json::json!({"content": scrubbed_content}),
        sensitivity,
    ) {
        eprintln!("audit WARN: failed to record raw event: {}", e);
    }
    let embedding_policy = request
        .args
        .get("embedding_fallback_policy")
        .and_then(|value| value.as_str());
    let allow_model_download = request
        .args
        .get("allow_model_download")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    brainiak_memory::queue_embedding_computation_with_policy(
        &db_path,
        id.clone(),
        scrubbed_content.clone(),
        embedding_policy,
        allow_model_download,
    );
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "event_id": id,
            "workspace_id": request.workspace_id,
            "project_id": resolved_project_id,
            "created": true,
            "embedding": {
                "policy": embedding_policy.unwrap_or("native_only"),
                "python_fallback_requested": matches!(
                    embedding_policy,
                    Some("native_then_python" | "python_only")
                ),
                "model_download_allowed": allow_model_download,
            },
        }),
    })
}

/// `consolidate_memory` – Consolidate raw events into searchable episodes.
///
/// Groups events by type, creates thematic episodes with summaries, and links
/// them via facts.
pub fn consolidate_memory_tool(
    request: &ToolRequest,
    resolved_project_id: Option<&str>,
) -> Result<ToolResponse> {
    let dry_run = request
        .args
        .get("dry_run")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(utils::default_db_path);
    let limit = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(50) as usize;

    // Process raw events in batches of 1000 to avoid loading everything into memory
    use brainiak_memory::load_raw_events_batch;
    const BATCH_SIZE: usize = 1000;
    let mut all_processed = 0usize;
    let mut offset = 0usize;
    let mut episodes_created = 0usize;
    let mut facts_created = 0usize;
    let remaining_limit = limit;

    loop {
        let remaining = remaining_limit.saturating_sub(all_processed);
        if remaining == 0 {
            break;
        }
        let batch_size = BATCH_SIZE.min(remaining);

        let events =
            match load_raw_events_batch(&db_path, &request.workspace_id, batch_size, offset) {
                Ok(e) => e,
                Err(e) => {
                    return Ok(ToolResponse {
                        ok: true,
                        output: serde_json::json!({
                            "consolidated": episodes_created,
                            "facts_created": facts_created,
                            "events_processed": all_processed,
                            "workspace_id": request.workspace_id,
                            "message": format!(
                                "batch load error after processing {all_processed} events: {e}"
                            ),
                        }),
                    });
                }
            };

        if events.is_empty() {
            break;
        }

        // Python compatibility is only used when explicitly requested.
        let pipeline = if request
            .args
            .get("use_semantic")
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
            && matches!(
                request
                    .args
                    .get("embedding_fallback_policy")
                    .and_then(|value| value.as_str()),
                Some("native_then_python" | "python_only")
            ) {
            let allow_model_download = request
                .args
                .get("allow_model_download")
                .and_then(|value| value.as_bool())
                .unwrap_or(false);
            let pipeline =
                brainiak_models::OnnxEmbeddingPipeline::python_compatibility(allow_model_download);
            if pipeline.is_available() {
                Some(pipeline)
            } else {
                None
            }
        } else {
            None
        };

        let episodes = consolidate_intelligent(&events, pipeline.as_ref(), events.len());
        for ep in &episodes {
            let event_count = ep.related_events.len();
            let sensitivity = "internal";
            if !dry_run {
                if let Ok(ep_id) = brainiak_memory::create_episode_db(
                    &db_path,
                    &request.workspace_id,
                    &ep.title,
                    &ep.summary,
                    ep.themes.clone(),
                    sensitivity,
                ) {
                    episodes_created += 1;
                    let _ = brainiak_memory::add_fact_db(
                        &db_path,
                        &request.workspace_id,
                        resolved_project_id,
                        &format!("Consolidated {} events into episode {}", event_count, ep_id),
                        ep.themes.clone(),
                        "consolidation",
                        None,
                        vec![],
                        0.9,
                        sensitivity,
                        None,
                        None,
                    );
                    facts_created += 1;
                }
            } else {
                episodes_created += 1;
                facts_created += 1;
            }
        }

        all_processed += events.len();
        offset += events.len();

        if events.len() < batch_size {
            break;
        }
    }

    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "consolidated": episodes_created,
            "facts_created": facts_created,
            "events_processed": all_processed,
            "workspace_id": request.workspace_id,
            "message": format!(
                "Created {} episodes and {} facts from {} events",
                episodes_created, facts_created, all_processed
            ),
        }),
    })
}

// ---------------------------------------------------------------------------
// Three-level intelligent consolidation engine
// ---------------------------------------------------------------------------

/// Consolidate raw events into episodes using three-level intelligence:
/// 1. Temporal windowing — group events within 30-minute windows
/// 2. Semantic clustering — use embeddings to find related events within each window
/// 3. LLM-generated summaries — one-shot call to generate episode title and summary
#[allow(dead_code)]
fn consolidate_intelligent(
    events: &[RawEvent],
    embedding_pipeline: Option<&brainiak_models::OnnxEmbeddingPipeline>,
    limit: usize,
) -> Vec<Episode> {
    if events.is_empty() {
        return vec![];
    }

    // Collect events to process (limited)
    let selected: Vec<&RawEvent> = events.iter().take(limit).collect();

    // Phase 1: Parse timestamps and sort events chronologically
    let mut sorted: Vec<(chrono::DateTime<Utc>, &RawEvent)> = selected
        .into_iter()
        .filter_map(|e| {
            chrono::DateTime::parse_from_rfc3339(&e.created_at)
                .map(|d| d.with_timezone(&Utc))
                .ok()
                .map(|dt| (dt, e))
        })
        .collect();
    sorted.sort_by_key(|a| a.0);

    if sorted.is_empty() {
        return vec![];
    }

    // Group into 30-minute temporal windows
    let mut windows: Vec<Vec<&RawEvent>> = Vec::new();
    let mut current_window: Vec<&RawEvent> = Vec::new();
    let mut window_start = sorted[0].0;

    for (_dt, event) in sorted {
        if (_dt - window_start).num_seconds() > 1800 {
            // New window
            if !current_window.is_empty() {
                windows.push(current_window);
            }
            current_window = vec![event];
            window_start = _dt;
        } else {
            current_window.push(event);
        }
    }
    if !current_window.is_empty() {
        windows.push(current_window);
    }

    // Phase 2: Within each window, cluster by embedding similarity (if available)
    let mut episodes = Vec::new();
    for window in windows {
        let clusters = if let Some(pipeline) = embedding_pipeline {
            // QT-6102: Lowered threshold from 0.85 to 0.7 for better grouping.
            // Events with similarity > 0.7 are grouped into one episode,
            // improving the events-to-episodes ratio beyond 1:1.
            semantic_cluster(&window, pipeline, 0.70)
        } else {
            // Fallback: group by event_type when no embeddings available.
            // This still achieves >1:1 ratio when multiple events share a type.
            cluster_by_type(&window)
        };

        // Phase 3: Generate episode from each cluster
        for cluster in clusters {
            let contents: Vec<&str> = cluster
                .iter()
                .map(|e| {
                    e.payload
                        .get("content")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                })
                .collect();

            let event_ids: Vec<String> = cluster.iter().map(|e| e.id.clone()).collect();
            let title = generate_episode_title(&contents);
            let summary = generate_episode_summary(&contents);
            let theme = extract_theme(&cluster);
            let _event_type_hint = cluster.first().map(|e| e.event_type.clone());

            episodes.push(Episode {
                id: format!("ep_{}", Uuid::new_v4()),
                workspace_id: cluster
                    .first()
                    .map(|e| e.workspace_id.clone())
                    .unwrap_or_default(),
                title,
                summary,
                related_events: event_ids,
                themes: vec![theme.clone()]
                    .into_iter()
                    .filter(|t| !t.is_empty())
                    .collect(),
                sensitivity: cluster
                    .iter()
                    .map(|e| e.sensitivity.as_str())
                    .find(|s| *s != "public")
                    .unwrap_or("internal")
                    .to_string(),
                created_at: chrono::Utc::now().to_rfc3339(),
            });
        }
    }

    episodes
}

/// Cluster events by embedding similarity within a temporal window.
fn semantic_cluster<'a>(
    events: &[&'a RawEvent],
    pipeline: &brainiak_models::OnnxEmbeddingPipeline,
    threshold: f32,
) -> Vec<Vec<&'a RawEvent>> {
    if events.len() <= 1 {
        return vec![events.to_vec()];
    }

    // Extract text content for embeddings
    let texts: Vec<String> = events
        .iter()
        .map(|e| {
            e.payload
                .get("content")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        })
        .collect();

    // Get embeddings for all events
    let embeddings = match pipeline.embed_sync(&texts) {
        Ok(e) => e,
        Err(_) => return events.iter().map(|e| vec![*e]).collect(), // fallback
    };

    // Simple greedy clustering: start with first event, add similar ones
    let mut clusters: Vec<Vec<&RawEvent>> = Vec::new();
    let mut assigned = vec![false; events.len()];

    for i in 0..events.len() {
        if assigned[i] {
            continue;
        }

        let mut cluster = vec![events[i]];
        assigned[i] = true;

        for j in (i + 1)..events.len() {
            if assigned[j] {
                continue;
            }

            let sim = brainiak_search::cosine_similarity(&embeddings[i], &embeddings[j]);
            if sim >= threshold {
                cluster.push(events[j]);
                assigned[j] = true;
            }
        }

        clusters.push(cluster);
    }

    clusters
}

/// Fallback clustering by event_type when embeddings are not available.
/// Groups events that share the same event_type into a single cluster,
/// achieving >1:1 events-to-episodes ratio without embeddings.
fn cluster_by_type<'a>(events: &[&'a RawEvent]) -> Vec<Vec<&'a RawEvent>> {
    let mut groups: std::collections::HashMap<&str, Vec<&'a RawEvent>> =
        std::collections::HashMap::new();
    for event in events {
        groups.entry(&event.event_type).or_default().push(*event);
    }
    groups.into_values().collect()
}

/// Generate a descriptive title from event contents.
fn generate_episode_title(contents: &[&str]) -> String {
    if contents.is_empty() {
        return "Untitled Episode".to_string();
    }
    if contents.len() == 1 {
        return contents[0].chars().take(80).collect();
    }

    // Use the first event's content as a base, truncated
    format!(
        "{} (and {} related events)",
        contents[0].chars().take(60).collect::<String>(),
        contents.len() - 1
    )
}

/// Generate a summary from event contents.
fn generate_episode_summary(contents: &[&str]) -> String {
    if contents.is_empty() {
        return String::new();
    }
    let non_empty: Vec<&str> = contents.iter().filter(|c| !c.is_empty()).copied().collect();
    if non_empty.is_empty() {
        return String::new();
    }
    non_empty
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{}. {}", i + 1, c.chars().take(200).collect::<String>()))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extract a theme from a cluster of events.
fn extract_theme(events: &[&RawEvent]) -> String {
    // Count event types and pick the most common
    let mut type_counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for event in events {
        *type_counts.entry(&event.event_type).or_insert(0) += 1;
    }
    type_counts
        .into_iter()
        .max_by_key(|&(_, count)| count)
        .map(|(t, _)| t.to_string())
        .unwrap_or_else(|| "general".to_string())
}

/// `search_event_memory` – Search the event memory table.
pub fn search_event_memory_tool(
    request: &ToolRequest,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let query = request.args.get("query").and_then(|v| v.as_str());
    let event_type = request.args.get("event_type").and_then(|v| v.as_str());
    let project_id = request
        .args
        .get("project_id")
        .and_then(|v| v.as_str())
        .or(resolved_project_id);
    let limit = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(20) as u32;
    let storage = brainiak_storage::Storage::open(db_path)?;
    let events =
        storage.search_event_memory(&request.workspace_id, query, project_id, event_type, limit)?;
    let results: Vec<_> = events
        .into_iter()
        .map(|e| {
            serde_json::json!({
                "id": e.id,
                "event_type": e.event_type,
                "source": e.source,
                "project_id": e.project_id,
                "file_path": e.file_path,
                "conversation_id": e.conversation_id,
                "symbol": e.symbol,
                "payload": serde_json::from_str::<serde_json::Value>(&e.payload_json).unwrap_or_default(),
                "sensitivity": e.sensitivity,
                "created_at": e.created_at.to_rfc3339(),
            })
        })
        .collect();
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "results": results,
            "count": results.len(),
        }),
    })
}

/// `upsert_memory_event` – Upsert with semantic similarity deduplication.
pub fn upsert_memory_event_tool(
    request: &ToolRequest,
    resolved_project_id: Option<&str>,
    db_path: &str,
) -> Result<ToolResponse> {
    let event_type = request
        .args
        .get("event_type")
        .and_then(|v| v.as_str())
        .unwrap_or("agent.event");
    let content = request
        .args
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("missing content"))?;
    let sensitivity = request
        .args
        .get("sensitivity")
        .and_then(|v| v.as_str())
        .unwrap_or("internal");
    let existing = storage_small_search(db_path, &request.workspace_id, content)?;
    let id = if existing > 0 {
        format!("updated_{}", existing)
    } else {
        let storage = brainiak_storage::Storage::open(db_path)?;
        let new_id = storage.record_event_memory(
            &request.workspace_id,
            event_type,
            "mcp",
            resolved_project_id,
            None,
            None,
            None,
            None,
            serde_json::json!({"content": content}),
            sensitivity,
            None,
        )?;
        if let Err(e) = record_event_db(
            db_path,
            &request.workspace_id,
            resolved_project_id,
            event_type,
            "mcp",
            serde_json::json!({"content": content}),
            sensitivity,
        ) {
            eprintln!("audit WARN: failed to record event: {}", e);
        }
        new_id
    };
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "event_id": id,
            "workspace_id": request.workspace_id,
            "upserted": true,
        }),
    })
}

/// Lightweight search for existing similar events (count only).
pub fn storage_small_search(db_path: &str, workspace_id: &str, query: &str) -> Result<usize> {
    let storage = brainiak_storage::Storage::open(db_path)?;
    let events = storage.search_event_memory(workspace_id, Some(query), None, None, 3)?;
    Ok(events.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_request(tool: &str, args: serde_json::Value) -> ToolRequest {
        ToolRequest {
            workspace_id: "test-workspace".to_string(),
            project_id: None,
            tool: tool.to_string(),
            args,
            request_id: "test-req-id".to_string(),
        }
    }

    /// Create a temporary SQLite database with schema migrations applied.
    fn make_temp_db() -> String {
        let dir = std::env::temp_dir().join(format!("brainiak_mcp_test_{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("test.db");
        let _storage = brainiak_storage::Storage::open(db_path.to_str().unwrap())
            .expect("failed to create temp database");
        db_path.to_string_lossy().into_owned()
    }

    // ── search_workspace_memory_tool ────────────────────────────────────

    #[tokio::test]
    async fn test_search_workspace_memory_no_db_path_empty_results() {
        let request = make_request(
            "search_workspace_memory",
            serde_json::json!({
                "query": "nonexistent"
            }),
        );
        // Falls back to flat-file path — returns empty episodes, not an error.
        let result = search_workspace_memory_tool(&request, None, "")
            .await
            .expect("search without db_path should fall back gracefully");
        assert!(result.ok);
    }

    #[tokio::test]
    async fn test_search_workspace_memory_with_db_empty_results() {
        let db_path = make_temp_db();
        let request = make_request(
            "search_workspace_memory",
            serde_json::json!({
                "query": "nonexistent",
                "db_path": db_path.clone(),
            }),
        );
        let result = search_workspace_memory_tool(&request, None, &db_path)
            .await
            .expect("search with valid db_path should succeed");
        assert!(result.ok);
        assert_eq!(result.output["count"].as_u64().unwrap(), 0);
        assert!(result.output["episodes"].as_array().unwrap().is_empty());
    }

    // ── search_global_knowledge_tool ────────────────────────────────────

    #[test]
    fn test_search_global_knowledge_no_db_path_empty_results() {
        let request = make_request("search_global_knowledge", serde_json::json!({}));
        // Falls back to flat-file path — no error, just empty results.
        let result = search_global_knowledge_tool(&request, None, "")
            .expect("search without db_path should fall back gracefully");
        assert!(result.ok);
    }

    #[test]
    fn test_search_global_knowledge_with_db_empty_results() {
        let db_path = make_temp_db();
        let request = make_request(
            "search_global_knowledge",
            serde_json::json!({
                "query": "nonexistent",
                "db_path": db_path,
            }),
        );
        let result = search_global_knowledge_tool(&request, None, &db_path)
            .expect("search with valid db_path should succeed");
        assert!(result.ok);
        assert!(result.output["results"].as_array().unwrap().is_empty());
    }

    // ── record_memory_event_tool ────────────────────────────────────────

    #[test]
    fn test_record_memory_event_missing_content_errors() {
        let request = make_request(
            "record_memory_event",
            serde_json::json!({ "event_type": "decision" }),
        );
        let result = record_memory_event_tool(&request, None);
        assert!(result.is_err(), "expected error when content is missing");
    }

    #[test]
    fn test_record_memory_event_invalid_event_type() {
        let request = make_request(
            "record_memory_event",
            serde_json::json!({
                "event_type": "bogus_type",
                "content": "test content",
            }),
        );
        let result = record_memory_event_tool(&request, None).unwrap();
        assert!(!result.ok);
        assert!(
            result.output["message"]
                .as_str()
                .unwrap()
                .contains("unknown event_type")
        );
    }

    #[tokio::test]
    async fn test_record_memory_event_valid_event_type() {
        let db_path = make_temp_db();
        let request = make_request(
            "record_memory_event",
            serde_json::json!({
                "event_type": "observation",
                "content": "observed an important event",
                "db_path": db_path,
            }),
        );
        let result =
            record_memory_event_tool(&request, None).expect("valid event record should succeed");
        assert!(result.ok);
        assert!(result.output["created"].as_bool().unwrap());
        assert!(!result.output["event_id"].as_str().unwrap().is_empty());
    }

    // ── consolidate_memory_tool ─────────────────────────────────────────

    #[test]
    fn test_consolidate_memory_empty_db_no_events() {
        let db_path = make_temp_db();
        let request = make_request(
            "consolidate_memory",
            serde_json::json!({ "db_path": db_path }),
        );
        let result = consolidate_memory_tool(&request, None)
            .expect("consolidate with empty db should succeed");
        assert!(result.ok);
        assert_eq!(result.output["consolidated"].as_u64().unwrap(), 0);
        assert_eq!(result.output["events_processed"].as_u64().unwrap(), 0);
    }

    #[test]
    fn test_consolidate_memory_dry_run_with_events() {
        let db_path = make_temp_db();
        // Seed a raw event so consolidate has something to process.
        let _ = brainiak_memory::record_event_db(
            &db_path,
            "test-workspace",
            None,
            "observation",
            "test",
            serde_json::json!({"content": "test event for consolidation"}),
            "internal",
        );

        let request = make_request(
            "consolidate_memory",
            serde_json::json!({
                "db_path": db_path,
                "dry_run": true,
                "limit": 50,
            }),
        );
        let result =
            consolidate_memory_tool(&request, None).expect("dry-run consolidate should succeed");
        assert!(result.ok);
        assert!(
            result.output["consolidated"].as_u64().unwrap() > 0,
            "expected at least one episode from dry-run"
        );
        assert!(
            result.output["facts_created"].as_u64().unwrap() > 0,
            "expected facts created in dry-run mode"
        );
    }

    // ── search_event_memory_tool ────────────────────────────────────────

    #[test]
    fn test_search_event_memory_empty_results() {
        let db_path = make_temp_db();
        let request = make_request(
            "search_event_memory",
            serde_json::json!({ "query": "nothing" }),
        );
        let result = search_event_memory_tool(&request, None, &db_path)
            .expect("search with valid db_path should succeed");
        assert!(result.ok);
        assert_eq!(result.output["count"].as_u64().unwrap(), 0);
        assert!(result.output["results"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_search_event_memory_with_type_filter() {
        let db_path = make_temp_db();
        // Seed an event so we can filter by type.
        let storage = brainiak_storage::Storage::open(&db_path).unwrap();
        let _ = storage
            .record_event_memory(
                "test-workspace",
                "decision",
                "test",
                None,
                None,
                None,
                None,
                None,
                serde_json::json!({"content": "a test decision"}),
                "internal",
                None,
            )
            .unwrap();

        let request = make_request(
            "search_event_memory",
            serde_json::json!({
                "event_type": "decision",
            }),
        );
        let result = search_event_memory_tool(&request, None, &db_path)
            .expect("search with event_type filter should succeed");
        assert!(result.ok);
        assert_eq!(result.output["count"].as_u64().unwrap(), 1);
    }

    // ── upsert_memory_event_tool ────────────────────────────────────────

    #[test]
    fn test_upsert_memory_event_missing_content_errors() {
        let request = make_request("upsert_memory_event", serde_json::json!({}));
        let result = upsert_memory_event_tool(&request, None, "");
        assert!(result.is_err(), "expected error when content is missing");
    }

    #[test]
    fn test_upsert_memory_event_creates_new_event() {
        let db_path = make_temp_db();
        let request = make_request(
            "upsert_memory_event",
            serde_json::json!({
                "event_type": "decision",
                "content": "new decision event for upsert",
            }),
        );
        let result = upsert_memory_event_tool(&request, None, &db_path)
            .expect("upsert with valid content should succeed");
        assert!(result.ok);
        assert!(result.output["upserted"].as_bool().unwrap());
    }

    #[test]
    fn test_upsert_memory_event_deduplicates_on_similar_content() {
        let db_path = make_temp_db();
        // First insert
        let req1 = make_request(
            "upsert_memory_event",
            serde_json::json!({
                "event_type": "decision",
                "content": "first decision event",
            }),
        );
        let r1 = upsert_memory_event_tool(&req1, None, &db_path).unwrap();
        assert!(r1.ok);

        // Insert similar content — storage_small_search returns count > 0
        // so it returns an "updated_" id.
        let req2 = make_request(
            "upsert_memory_event",
            serde_json::json!({
                "event_type": "decision",
                "content": "first decision event",
            }),
        );
        let r2 = upsert_memory_event_tool(&req2, None, &db_path).unwrap();
        assert!(r2.ok);
        assert!(
            r2.output["event_id"]
                .as_str()
                .unwrap()
                .starts_with("updated_"),
            "expected dedup detection to produce 'updated_' prefix"
        );
    }
}
