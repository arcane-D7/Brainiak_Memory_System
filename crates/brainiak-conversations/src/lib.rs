//! Conversation import module for Brainiak.
//!
//! Detects and imports coding assistant chat histories (VS Code/Copilot,
//! Claude Code, Cursor, etc.) into Brainiak's normalized conversation tables.
//! The importer never writes to the source storage — it's strictly read-only.

use anyhow::Result;
use brainiak_core::{
    CompactionMarker, Conversation, ConversationImportRun, ConversationMessage, ConversationSource,
};
use brainiak_storage::Storage;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use uuid::Uuid;
use walkdir::WalkDir;

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Detect available chat sources on this machine.
pub fn detect_sources() -> Vec<DetectedSource> {
    let mut sources = Vec::new();

    // VS Code / Copilot chat transcripts
    if let Ok(appdata) = std::env::var("APPDATA") {
        let base = PathBuf::from(&appdata)
            .join("Code - Insiders")
            .join("User")
            .join("workspaceStorage");
        if base.exists() {
            for entry in WalkDir::new(&base)
                .max_depth(5)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if entry.file_type().is_dir()
                    && entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with("chat-session-resources")
                {
                    sources.push(DetectedSource {
                        source: ConversationSource::VSCodeCopilot,
                        path: entry.path().to_string_lossy().into_owned(),
                        description: "VS Code Copilot chat session resources".to_string(),
                    });
                }
            }
            // Also check for transcript JSONL files
            let transcripts_dir = PathBuf::from(&appdata)
                .join("Code - Insiders")
                .join("User")
                .join("workspaceStorage");
            for entry in WalkDir::new(&transcripts_dir)
                .max_depth(7)
                .into_iter()
                .filter_map(|e| e.ok())
            {
                if entry.file_type().is_file()
                    && entry.file_name().to_string_lossy().ends_with(".jsonl")
                    && entry.path().to_string_lossy().contains("transcripts")
                {
                    sources.push(DetectedSource {
                        source: ConversationSource::VSCodeCopilot,
                        path: entry.path().to_string_lossy().into_owned(),
                        description: "VS Code Copilot transcript JSONL".to_string(),
                    });
                }
            }
        }
    }

    sources
}

/// Import a single JSONL transcript file into Brainiak storage.
pub fn import_jsonl_transcript(
    storage: &Storage,
    workspace_id: &str,
    project_id: Option<&str>,
    source_path: &Path,
) -> Result<ConversationImportResult> {
    let run_id = Uuid::new_v4().to_string();
    let mut run = ConversationImportRun {
        id: run_id.clone(),
        source_id: source_path.to_string_lossy().into_owned(),
        workspace_id: workspace_id.to_string(),
        project_id: project_id.map(|s| s.to_string()),
        source_path: Some(source_path.to_string_lossy().into_owned()),
        started_at: Utc::now(),
        finished_at: None,
        status: "running".to_string(),
        messages_imported: 0,
        messages_skipped: 0,
        errors_json: None,
    };

    let content = std::fs::read_to_string(source_path)?;
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    let content_hash = hex::encode(hasher.finalize());

    // Parse JSONL
    let mut messages: Vec<ParsedMessage> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    for (line_no, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<serde_json::Value>(trimmed) {
            Ok(val) => {
                let role = val
                    .get("role")
                    .and_then(|v| v.as_str())
                    .unwrap_or("unknown")
                    .to_string();
                let content = val
                    .get("content")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let timestamp = val
                    .get("timestamp")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let tool_calls = val.get("tool_calls").map(|v| v.to_string());

                messages.push(ParsedMessage {
                    index: line_no as u32,
                    role,
                    content,
                    timestamp,
                    tool_calls,
                    metadata: if val.as_object().is_some_and(|o| {
                        o.keys().any(|k| {
                            k != "role" && k != "content" && k != "timestamp" && k != "tool_calls"
                        })
                    }) {
                        Some(val.to_string())
                    } else {
                        None
                    },
                });
            }
            Err(e) => {
                errors.push(format!("line {}: {e}", line_no + 1));
                run.messages_skipped += 1;
            }
        }
    }

    if messages.is_empty() {
        run.status = "completed".to_string();
        run.finished_at = Some(Utc::now());
        run.errors_json = Some(serde_json::to_string(&errors).unwrap_or_default());
        storage.save_import_run(&run)?;
        return Ok(ConversationImportResult {
            run_id,
            conversation_id: None,
            messages_imported: 0,
            messages_skipped: run.messages_skipped,
            markers_detected: 0,
        });
    }

    // Create or update the conversation record
    let conv_id = Uuid::new_v4().to_string();
    let title = source_path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned());
    let first_ts = messages
        .first()
        .and_then(|m| m.timestamp.as_deref())
        .and_then(parse_iso);
    let last_ts = messages
        .last()
        .and_then(|m| m.timestamp.as_deref())
        .and_then(parse_iso);

    let conv = Conversation {
        id: conv_id.clone(),
        workspace_id: workspace_id.to_string(),
        project_id: project_id.map(|s| s.to_string()),
        source: ConversationSource::VSCodeCopilot,
        source_external_id: None,
        source_path: Some(source_path.to_string_lossy().into_owned()),
        title,
        message_count: messages.len() as u32,
        content_hash,
        started_at: first_ts,
        last_message_at: last_ts,
        imported_at: Utc::now(),
        last_imported_at: Some(Utc::now()),
    };
    storage.save_conversation(&conv)?;

    // Insert messages
    for msg in &messages {
        let msg_id = Uuid::new_v4().to_string();
        let cm = ConversationMessage {
            id: msg_id,
            conversation_id: conv_id.clone(),
            message_index: msg.index,
            role: msg.role.clone(),
            content: msg.content.clone(),
            tool_calls_json: msg.tool_calls.clone(),
            timestamp: msg.timestamp.as_deref().and_then(parse_iso),
            metadata_json: msg.metadata.clone(),
        };
        storage.save_conversation_message(&cm)?;
        run.messages_imported += 1;
    }

    // Detect compaction markers
    let markers = detect_compaction_markers(&messages);
    for marker in &markers {
        let mut m = marker.clone();
        m.conversation_id = conv_id.clone();
        storage.save_compaction_marker(&m)?;
    }

    run.status = "completed".to_string();
    run.finished_at = Some(Utc::now());
    if !errors.is_empty() {
        run.errors_json = Some(serde_json::to_string(&errors).unwrap_or_default());
    }
    storage.save_import_run(&run)?;

    Ok(ConversationImportResult {
        run_id,
        conversation_id: Some(conv_id),
        messages_imported: run.messages_imported,
        messages_skipped: run.messages_skipped,
        markers_detected: markers.len() as u32,
    })
}

/// Import VS Code Copilot transcripts JSONL files.
///
/// Walks `$APPDATA/Code - Insiders/User/workspaceStorage/*/GitHub.copilot-chat/transcripts/*.jsonl`
/// and imports each session as a conversation with user + assistant messages.
/// The model identifier is stored in `metadata_json` on assistant messages.
pub fn import_vscode_chat_sessions(
    storage: &Storage,
    workspace_id: &str,
    project_id: Option<&str>,
) -> Result<Vec<ConversationImportResult>> {
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    let base = PathBuf::from(&appdata)
        .join("Code - Insiders")
        .join("User")
        .join("workspaceStorage");

    if !base.exists() {
        return Ok(vec![]);
    }

    let mut results = Vec::new();

    for entry in WalkDir::new(&base)
        .max_depth(3)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if entry.file_type().is_dir()
            && entry.file_name().to_string_lossy() == "transcripts"
            && entry.path().to_string_lossy().contains("copilot-chat")
            && let Ok(dir_entries) = std::fs::read_dir(entry.path())
        {
            for file_entry in dir_entries.filter_map(|e| e.ok()) {
                let path = file_entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
                    match import_single_vscode_transcript(storage, workspace_id, project_id, &path)
                    {
                        Ok(Some(result)) => results.push(result),
                        Ok(None) => {}
                        Err(e) => eprintln!(
                            "[brainiak-conversations] error importing {}: {e}",
                            path.display()
                        ),
                    }
                }
            }
        }
    }

    Ok(results)
}

/// Parse and import a single VS Code chatSessions JSONL file.
///
/// VS Code writes sessions incrementally as patches:
/// - kind=0: base state with initial requests array
/// - kind=2, k=["requests"]: full array replacement (rare, usually just 1 request)
/// - kind=2, k=["requests","N","response"]: patch response into request N
/// - kind=1, k=["requests","N","completionTokens"]: metadata patch for request N
///
/// We accumulate all requests by applying patches chronologically.
#[allow(dead_code)]
fn import_single_vscode_chat_session(
    storage: &Storage,
    workspace_id: &str,
    project_id: Option<&str>,
    path: &Path,
) -> Result<Option<ConversationImportResult>> {
    let content = std::fs::read_to_string(path)?;
    if content.trim().is_empty() {
        return Ok(None);
    }

    let mut base_v: Option<serde_json::Value> = None;
    let mut custom_title: Option<String> = None;
    // Map of request index → request value, accumulated from all patches
    let mut requests_map: std::collections::BTreeMap<usize, serde_json::Value> =
        std::collections::BTreeMap::new();
    // Track if we got any full-array updates
    let _got_full_array = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };

        let kind = val.get("kind").and_then(|v| v.as_i64()).unwrap_or(-1);
        match kind {
            0 => {
                base_v = val.get("v").cloned();
                // Extract initial requests
                if let Some(reqs) = base_v
                    .as_ref()
                    .and_then(|v| v.get("requests"))
                    .and_then(|v| v.as_array())
                {
                    for (idx, req) in reqs.iter().enumerate() {
                        requests_map.insert(idx, req.clone());
                    }
                }
                // Extract initial customTitle
                if let Some(t) = base_v
                    .as_ref()
                    .and_then(|v| v.get("customTitle"))
                    .and_then(|v| v.as_str())
                {
                    custom_title = Some(t.to_string());
                }
            }
            1 | 2 => {
                let keys = val
                    .get("k")
                    .and_then(|v| v.as_array())
                    .cloned()
                    .unwrap_or_default();
                if keys.is_empty() {
                    continue;
                }
                let first = keys[0].as_str().unwrap_or("");
                if first == "customTitle" {
                    if let Some(t) = val.get("v").and_then(|v| v.as_str()) {
                        custom_title = Some(t.to_string());
                    }
                } else if first == "requests" {
                    if keys.len() == 1 {
                        // Full array replacement
                        if let Some(arr) = val.get("v").and_then(|v| v.as_array()) {
                            requests_map.clear();
                            for (idx, req) in arr.iter().enumerate() {
                                requests_map.insert(idx, req.clone());
                            }
                        }
                    } else if keys.len() >= 3 {
                        // Patch: ["requests", "N", "response"] or ["requests", "N", "completionTokens"]
                        if let Ok(req_idx) = keys[1].as_str().unwrap_or("0").parse::<usize>() {
                            let patch_value =
                                val.get("v").cloned().unwrap_or(serde_json::Value::Null);
                            let field = keys[2].as_str().unwrap_or("");

                            // Get or create the request entry
                            let mut req = requests_map
                                .get(&req_idx)
                                .cloned()
                                .unwrap_or_else(|| serde_json::json!({}));

                            if field == "response" {
                                // response patches come as arrays of parts or objects
                                if let Some(arr) = patch_value.as_array() {
                                    // Merge response parts
                                    let existing = req
                                        .get("response")
                                        .and_then(|v| v.as_array())
                                        .cloned()
                                        .unwrap_or_default();
                                    let mut merged = existing;
                                    for part in arr {
                                        merged.push(part.clone());
                                    }
                                    if let Some(obj) = req.as_object_mut() {
                                        obj.insert(
                                            "response".to_string(),
                                            serde_json::Value::Array(merged),
                                        );
                                    }
                                } else if !patch_value.is_null() {
                                    // Single value patch
                                    if let Some(obj) = req.as_object_mut() {
                                        obj.insert("response".to_string(), patch_value);
                                    }
                                }
                            } else {
                                // Other fields: completionTokens, timestamp, etc.
                                if let Some(obj) = req.as_object_mut() {
                                    obj.insert(field.to_string(), patch_value);
                                }
                            }

                            requests_map.insert(req_idx, req);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let Some(state) = base_v else { return Ok(None) };

    // Convert map to sorted vector
    let mut requests: Vec<serde_json::Value> = Vec::new();
    for idx in 0..=*requests_map.keys().last().unwrap_or(&0) {
        if let Some(req) = requests_map.get(&idx) {
            requests.push(req.clone());
        }
    }

    let session_id = state
        .get("sessionId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if session_id.is_empty() || requests.is_empty() {
        return Ok(None);
    }

    // Stable conversation ID derived from session ID
    let conv_id = format!("vsc_{}", session_id.replace('-', ""));

    // Content hash for de-duplication
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    let content_hash = hex::encode(hasher.finalize());

    let creation_ts = state
        .get("creationDate")
        .and_then(|v| v.as_i64())
        .and_then(|ms| {
            chrono::DateTime::from_timestamp(ms / 1000, ((ms % 1000) * 1_000_000) as u32)
        });

    let title = custom_title
        .or_else(|| {
            // Try to infer title from first user message
            requests
                .first()
                .and_then(|r| r.get("message"))
                .and_then(|m| m.get("text"))
                .and_then(|t| t.as_str())
                .map(|s| s.chars().take(80).collect::<String>())
        })
        .unwrap_or_else(|| format!("Chat {}", &session_id.chars().take(8).collect::<String>()));

    let mut messages: Vec<ConversationMessage> = Vec::new();
    let mut last_ts = creation_ts;

    for (req_idx, req) in requests.iter().enumerate() {
        let ts_ms = req.get("timestamp").and_then(|v| v.as_i64());
        let ts = ts_ms.and_then(|ms| {
            chrono::DateTime::from_timestamp(ms / 1000, ((ms % 1000) * 1_000_000) as u32)
        });
        if ts.is_some() {
            last_ts = ts;
        }

        let model_id = req
            .get("modelId")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let model_short = model_id
            .split('/')
            .next_back()
            .unwrap_or(&model_id)
            .to_string();

        // User message
        let user_text = req
            .get("message")
            .and_then(|m| m.get("text"))
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_string();

        if !user_text.is_empty() {
            messages.push(ConversationMessage {
                id: Uuid::new_v4().to_string(),
                conversation_id: conv_id.clone(),
                message_index: (req_idx * 2) as u32,
                role: "user".to_string(),
                content: user_text,
                tool_calls_json: None,
                timestamp: ts,
                metadata_json: None,
            });
        }

        // Assistant response — collect text parts
        let response_parts = req
            .get("response")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();

        let text_content: String = response_parts
            .iter()
            .filter(|p| p.get("kind").and_then(|v| v.as_str()) == Some("text"))
            .filter_map(|p| p.get("value").and_then(|v| v.as_str()))
            .collect::<Vec<_>>()
            .join("\n");

        let thinking: String = response_parts
            .iter()
            .filter(|p| p.get("kind").and_then(|v| v.as_str()) == Some("thinking"))
            .filter_map(|p| p.get("value").and_then(|v| v.as_str()))
            .collect::<Vec<_>>()
            .join("\n");

        if !text_content.is_empty() || !response_parts.is_empty() {
            let meta = if thinking.is_empty() {
                serde_json::json!({ "model": model_short, "model_id": model_id })
            } else {
                serde_json::json!({ "model": model_short, "model_id": model_id, "thinking": thinking })
            };
            messages.push(ConversationMessage {
                id: Uuid::new_v4().to_string(),
                conversation_id: conv_id.clone(),
                message_index: (req_idx * 2 + 1) as u32,
                role: "assistant".to_string(),
                content: if text_content.is_empty() {
                    "[response pending]".to_string()
                } else {
                    text_content
                },
                tool_calls_json: None,
                timestamp: ts,
                metadata_json: Some(meta.to_string()),
            });
        }
    }

    if messages.is_empty() {
        return Ok(None);
    }

    let conv = Conversation {
        id: conv_id.clone(),
        workspace_id: workspace_id.to_string(),
        project_id: project_id.map(|s| s.to_string()),
        source: ConversationSource::VSCodeCopilot,
        source_external_id: Some(session_id),
        source_path: Some(path.to_string_lossy().into_owned()),
        title: Some(title),
        message_count: messages.len() as u32,
        content_hash,
        started_at: creation_ts,
        last_message_at: last_ts,
        imported_at: Utc::now(),
        last_imported_at: Some(Utc::now()),
    };
    storage.save_conversation(&conv)?;

    let imported = messages.len() as u32;
    for msg in messages {
        storage.save_conversation_message(&msg)?;
    }

    Ok(Some(ConversationImportResult {
        run_id: conv_id.clone(),
        conversation_id: Some(conv_id),
        messages_imported: imported,
        messages_skipped: 0,
        markers_detected: 0,
    }))
}

/// Extract the `customTitle` from a VS Code chatSessions JSONL file, if present.
fn extract_custom_title_from_chatsession(
    session_id: &str,
    transcript_path: &Path,
) -> Option<String> {
    // transcript is at .../workspaceStorage/{id}/GitHub.copilot-chat/transcripts/{session}.jsonl
    // chatSession is at .../workspaceStorage/{id}/chatSessions/{session}.jsonl
    // Need to go up 3 levels from transcript to reach workspaceStorage/{id}
    let chatsession_path = transcript_path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .map(|p| p.join("chatSessions").join(format!("{}.jsonl", session_id)))?;
    if !chatsession_path.exists() {
        return None;
    }
    let content = std::fs::read_to_string(&chatsession_path).ok()?;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let val = serde_json::from_str::<serde_json::Value>(trimmed).ok()?;
        let kind = val.get("kind").and_then(|v| v.as_i64()).unwrap_or(-1);
        if kind == 1 {
            let keys = val
                .get("k")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            if keys.len() == 1
                && keys[0].as_str() == Some("customTitle")
                && let Some(title) = val.get("v").and_then(|v| v.as_str())
            {
                return Some(title.to_string());
            }
        }
    }
    None
}

/// Parse and import a single VS Code transcript JSONL file.
///
/// VS Code transcripts use a sequential log format:
/// - type="session.start": contains sessionId, startTime
/// - type="user.message": user message, data.content
/// - type="assistant.message": assistant response, data.content, data.toolRequests
/// - type="tool.execution_start/complete": tool calls (ignored for now)
/// - type="assistant.turn_start/end": turn boundaries (ignored)
fn import_single_vscode_transcript(
    storage: &Storage,
    workspace_id: &str,
    project_id: Option<&str>,
    path: &Path,
) -> Result<Option<ConversationImportResult>> {
    let content = std::fs::read_to_string(path)?;
    if content.trim().is_empty() {
        return Ok(None);
    }

    let session_id = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    if session_id.is_empty() {
        return Ok(None);
    }

    let mut messages: Vec<ConversationMessage> = Vec::new();
    let mut last_ts: Option<chrono::DateTime<Utc>> = None;
    let mut current_user_text: Option<String> = None;
    let mut current_user_ts: Option<chrono::DateTime<Utc>> = None;
    let mut msg_idx = 0u32;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };

        let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let ts_str = val.get("timestamp").and_then(|v| v.as_str());
        let ts = ts_str.and_then(|s| {
            chrono::DateTime::parse_from_rfc3339(s)
                .ok()
                .map(|d| d.with_timezone(&Utc))
        });
        if ts.is_some() {
            last_ts = ts;
        }

        match msg_type {
            "user.message" => {
                // Flush previous user message if any (shouldn't happen normally)
                if let Some(text) = current_user_text.take() {
                    messages.push(ConversationMessage {
                        id: Uuid::new_v4().to_string(),
                        conversation_id: format!("vsc_{}", session_id.replace('-', "")),
                        message_index: msg_idx,
                        role: "user".to_string(),
                        content: text,
                        tool_calls_json: None,
                        timestamp: current_user_ts,
                        metadata_json: None,
                    });
                    msg_idx += 1;
                }
                if let Some(text) = val
                    .get("data")
                    .and_then(|d| d.get("content"))
                    .and_then(|c| c.as_str())
                {
                    current_user_text = Some(text.to_string());
                    current_user_ts = ts;
                }
            }
            "assistant.message" => {
                // First flush any pending user message
                if let Some(text) = current_user_text.take() {
                    messages.push(ConversationMessage {
                        id: Uuid::new_v4().to_string(),
                        conversation_id: format!("vsc_{}", session_id.replace('-', "")),
                        message_index: msg_idx,
                        role: "user".to_string(),
                        content: text,
                        tool_calls_json: None,
                        timestamp: current_user_ts,
                        metadata_json: None,
                    });
                    msg_idx += 1;
                }

                let data = val.get("data");
                let text_content = data
                    .and_then(|d| d.get("content"))
                    .and_then(|c| c.as_str())
                    .unwrap_or("")
                    .to_string();

                // Extract model from data.modelId or fallback
                let model_id = data
                    .and_then(|d| d.get("modelId"))
                    .and_then(|m| m.as_str())
                    .unwrap_or("")
                    .to_string();
                let model_short = model_id
                    .split('/')
                    .next_back()
                    .unwrap_or(&model_id)
                    .to_string();

                let meta = if model_short.is_empty() {
                    None
                } else {
                    Some(
                        serde_json::json!({ "model": model_short, "model_id": model_id })
                            .to_string(),
                    )
                };

                // Only store non-empty assistant messages, or if there are toolRequests
                let has_tools = data
                    .and_then(|d| d.get("toolRequests"))
                    .map(|t| !t.as_array().map(|a| a.is_empty()).unwrap_or(true))
                    .unwrap_or(false);

                if !text_content.is_empty() || has_tools {
                    messages.push(ConversationMessage {
                        id: Uuid::new_v4().to_string(),
                        conversation_id: format!("vsc_{}", session_id.replace('-', "")),
                        message_index: msg_idx,
                        role: "assistant".to_string(),
                        content: if text_content.is_empty() {
                            "[tool calls]".to_string()
                        } else {
                            text_content
                        },
                        tool_calls_json: data
                            .and_then(|d| d.get("toolRequests"))
                            .map(|t| t.to_string()),
                        timestamp: ts,
                        metadata_json: meta,
                    });
                    msg_idx += 1;
                }
            }
            _ => {}
        }
    }

    // Flush pending user message at end
    if let Some(text) = current_user_text.take() {
        messages.push(ConversationMessage {
            id: Uuid::new_v4().to_string(),
            conversation_id: format!("vsc_{}", session_id.replace('-', "")),
            message_index: msg_idx,
            role: "user".to_string(),
            content: text,
            tool_calls_json: None,
            timestamp: current_user_ts,
            metadata_json: None,
        });
    }

    if messages.is_empty() {
        return Ok(None);
    }

    let conv_id = format!("vsc_{}", session_id.replace('-', ""));
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    let content_hash = hex::encode(hasher.finalize());

    // Title: prefer customTitle from chatSessions, then first user message, then sessionId
    let title = extract_custom_title_from_chatsession(&session_id, path).or_else(|| {
        messages
            .iter()
            .find(|m| m.role == "user")
            .map(|m| m.content.chars().take(80).collect::<String>())
    });

    let started_at = messages.first().and_then(|m| m.timestamp);
    let last_message_at = messages.last().and_then(|m| m.timestamp).or(last_ts);

    let conv = Conversation {
        id: conv_id.clone(),
        workspace_id: workspace_id.to_string(),
        project_id: project_id.map(|s| s.to_string()),
        source: ConversationSource::VSCodeCopilot,
        source_external_id: Some(session_id),
        source_path: Some(path.to_string_lossy().into_owned()),
        title,
        message_count: messages.len() as u32,
        content_hash,
        started_at,
        last_message_at,
        imported_at: Utc::now(),
        last_imported_at: Some(Utc::now()),
    };
    storage.save_conversation(&conv)?;

    let imported = messages.len() as u32;
    for msg in messages {
        storage.save_conversation_message(&msg)?;
    }

    Ok(Some(ConversationImportResult {
        run_id: conv_id.clone(),
        conversation_id: Some(conv_id),
        messages_imported: imported,
        messages_skipped: 0,
        markers_detected: 0,
    }))
}

/// Import all available sources for a workspace.
pub fn import_all_sources(
    storage: &Storage,
    workspace_id: &str,
    project_id: Option<&str>,
) -> Result<Vec<ConversationImportResult>> {
    // VS Code chatSessions: use specialized importer that accumulates patches into full messages
    let mut vscode = import_vscode_chat_sessions(storage, workspace_id, project_id)?;

    // Detected generic sources (legacy or non-VS-Code formats): use generic importer
    let sources = detect_sources();
    for src in &sources {
        // Skip VS Code sources already handled above
        if src.source == ConversationSource::VSCodeCopilot {
            continue;
        }
        let path = PathBuf::from(&src.path);
        match import_jsonl_transcript(storage, workspace_id, project_id, &path) {
            Ok(result) => vscode.push(result),
            Err(e) => {
                eprintln!("Error importing {}: {e}", src.path);
            }
        }
    }

    Ok(vscode)
}

// ---------------------------------------------------------------------------
// Compaction marker detection
// ---------------------------------------------------------------------------

/// Detect compaction/summarization markers in a list of messages.
fn detect_compaction_markers(messages: &[ParsedMessage]) -> Vec<CompactionMarker> {
    let mut markers = Vec::new();

    for (i, msg) in messages.iter().enumerate() {
        let low = msg.content.to_lowercase();

        let marker_type = if low.contains("compaction")
            || low.contains("compressed")
            || low.contains("compacted")
            || low.contains("summarized")
        {
            Some(("compaction", "Conversation compaction detected"))
        } else if low.contains("checkpoint") || low.contains("manual checkpoint") {
            Some(("checkpoint", "Manual checkpoint"))
        } else if low.contains("handoff") || low.contains("handing off") {
            Some(("handoff", "Agent handoff"))
        } else if low.contains("context pack") || low.contains("context_pack") {
            Some(("context_pack_generated", "Context pack generated"))
        } else if low.contains("decision") && msg.role == "assistant" {
            Some(("decision", "Decision recorded"))
        } else {
            None
        };

        if let Some((mtype, summary)) = marker_type {
            markers.push(CompactionMarker {
                id: Uuid::new_v4().to_string(),
                conversation_id: String::new(),
                message_index: i as u32,
                marker_type: mtype.to_string(),
                label: Some(msg.content.chars().take(120).collect()),
                summary: Some(summary.to_string()),
                detected_automatically: true,
                created_at: Utc::now(),
            });
        }
    }

    markers
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

struct ParsedMessage {
    index: u32,
    role: String,
    content: String,
    timestamp: Option<String>,
    tool_calls: Option<String>,
    metadata: Option<String>,
}

fn parse_iso(s: &str) -> Option<chrono::DateTime<Utc>> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// A detected chat source on this machine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedSource {
    pub source: ConversationSource,
    pub path: String,
    pub description: String,
}

/// Result of an import operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationImportResult {
    pub run_id: String,
    pub conversation_id: Option<String>,
    pub messages_imported: u32,
    pub messages_skipped: u32,
    pub markers_detected: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_sources() {
        let sources = detect_sources();
        for s in &sources {
            assert!(!s.path.is_empty());
        }
    }

    #[test]
    fn test_detect_compaction_markers_compaction() {
        let msgs = vec![ParsedMessage {
            index: 0,
            role: "assistant".to_string(),
            content: "The conversation was automatically compacted by the harness.".to_string(),
            timestamp: None,
            tool_calls: None,
            metadata: None,
        }];
        let markers = detect_compaction_markers(&msgs);
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].marker_type, "compaction");
    }

    #[test]
    fn test_detect_compaction_markers_handoff() {
        let msgs = vec![ParsedMessage {
            index: 5,
            role: "system".to_string(),
            content: "Handing off to the next agent for code review.".to_string(),
            timestamp: None,
            tool_calls: None,
            metadata: None,
        }];
        let markers = detect_compaction_markers(&msgs);
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].marker_type, "handoff");
    }

    #[test]
    fn test_no_false_positives() {
        let msgs = vec![ParsedMessage {
            index: 0,
            role: "user".to_string(),
            content: "Add a function to calculate totals.".to_string(),
            timestamp: None,
            tool_calls: None,
            metadata: None,
        }];
        let markers = detect_compaction_markers(&msgs);
        assert_eq!(markers.len(), 0);
    }
}
