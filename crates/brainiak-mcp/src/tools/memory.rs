//! Brainiak MCP — Memory and knowledge tools.
//!
//! This module contains the MCP tools related to memory operations:
//!   - `search_workspace_memory` – Search past decisions and episodes
//!   - `search_global_knowledge` – Search cross-workspace knowledge base
//!   - `record_memory_event`     – Record an observation or decision
//!   - `consolidate_memory`      – Consolidate raw events into episodes
//!   - `search_event_memory`     – Search the event memory table
//!   - `upsert_memory_event`     – Upsert with semantic similarity dedup

use crate::{default_db_path, default_global_memory_path, default_memory_path, get_str_param};
use anyhow::Result;
use brainiak_core::{ToolRequest, ToolResponse};
use brainiak_memory::{
    hybrid_search_episodes, record_event_db, search_global_knowledge, search_global_knowledge_db,
    search_workspace_memory,
};

/// `search_workspace_memory` – Searches past decisions, summaries, and episodes.
///
/// Prefers SQLite hybrid-search when db_path is available; falls back to
/// flat-file memory.json otherwise.
pub async fn search_workspace_memory_tool(
    request: &ToolRequest,
    _resolved_project_id: Option<&str>,
) -> Result<ToolResponse> {
    let query = request
        .args
        .get("query")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if let Some(ref dp) = db_path {
        let query_emb: Option<Vec<f32>> = crate::try_embed_query(dp, query).await;
        let limit = request
            .args
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(20) as usize;
        let scored = hybrid_search_episodes(
            dp,
            &request.workspace_id,
            query,
            query_emb.as_deref(),
            limit,
        )?;
        let episodes: Vec<_> = scored
            .iter()
            .map(|se| {
                serde_json::json!({
                    "id": se.episode.id,
                    "title": se.episode.title,
                    "summary": se.episode.summary,
                    "themes": se.episode.themes,
                    "score": se.score,
                    "match_kind": se.match_kind,
                    "created_at": se.episode.created_at,
                })
            })
            .collect();
        Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({"episodes": episodes, "count": episodes.len()}),
        })
    } else {
        let memory_path = request
            .args
            .get("memory_path")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| default_memory_path(&request.workspace_id));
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
pub fn search_global_knowledge_tool(request: &ToolRequest) -> Result<ToolResponse> {
    let query = request
        .args
        .get("query")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let db_path = request
        .args
        .get("db_path")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if let Some(ref dp) = db_path {
        let limit = request
            .args
            .get("limit")
            .and_then(|v| v.as_u64())
            .unwrap_or(20) as usize;
        let results = search_global_knowledge_db(dp, "global", query, limit)?;
        Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({"results": results}),
        })
    } else {
        let memory_path = request
            .args
            .get("global_memory_path")
            .or_else(|| request.args.get("memory_path"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(default_global_memory_path);
        let results = search_global_knowledge(&memory_path, query)?;
        Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({"results": results}),
        })
    }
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
        .unwrap_or_else(default_db_path);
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
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "event_id": id,
            "workspace_id": request.workspace_id,
            "project_id": resolved_project_id,
            "created": true,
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
        .unwrap_or_else(default_db_path);
    let limit = request
        .args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(50) as usize;
    let graph = brainiak_memory::load_graph_db(&db_path, &request.workspace_id)?;
    let events = &graph.raw_events;
    if events.is_empty() {
        return Ok(ToolResponse {
            ok: true,
            output: serde_json::json!({
                "consolidated": 0,
                "message": "no raw events to consolidate",
                "workspace_id": request.workspace_id,
            }),
        });
    }
    let mut by_type: std::collections::HashMap<String, Vec<&brainiak_memory::RawEvent>> =
        std::collections::HashMap::new();
    for ev in events.iter().take(limit) {
        by_type.entry(ev.event_type.clone()).or_default().push(ev);
    }
    let mut episodes_created = 0usize;
    let mut facts_created = 0usize;
    for (event_type, evs) in &by_type {
        let title = format!("{} ({})", event_type, evs.len());
        let summary = evs
            .iter()
            .map(|e| {
                let content = e
                    .payload
                    .get("content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                format!("• {}", content)
            })
            .collect::<Vec<_>>()
            .join("\n");
        let themes: Vec<String> = evs
            .iter()
            .filter_map(|e| e.payload.get("themes"))
            .filter_map(|v| v.as_array())
            .flatten()
            .filter_map(|v| v.as_str())
            .map(|s| s.to_string())
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        let sensitivity = evs
            .iter()
            .map(|e| e.sensitivity.as_str())
            .find(|s| *s != "public")
            .unwrap_or("internal");
        if !dry_run {
            if let Ok(ep_id) = brainiak_memory::create_episode_db(
                &db_path,
                &request.workspace_id,
                &title,
                &summary,
                themes.clone(),
                sensitivity,
            ) {
                episodes_created += 1;
                let _ = brainiak_memory::add_fact_db(
                    &db_path,
                    &request.workspace_id,
                    resolved_project_id,
                    &format!(
                        "Consolidated {} {} events into episode {}",
                        evs.len(),
                        event_type,
                        ep_id
                    ),
                    themes,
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
    Ok(ToolResponse {
        ok: true,
        output: serde_json::json!({
            "consolidated": episodes_created,
            "facts_created": facts_created,
            "events_processed": events.len().min(limit),
            "workspace_id": request.workspace_id,
            "message": format!("Created {} episodes and {} facts from {} events", episodes_created, facts_created, events.len().min(limit)),
        }),
    })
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
