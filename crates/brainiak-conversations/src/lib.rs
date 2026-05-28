//! Conversation import module for Brainiak.
//!
//! Detects and imports coding assistant chat histories (VS Code/Copilot,
//! Claude Code, Cursor, etc.) into Brainiak's normalized conversation tables.
//! The importer never writes to the source storage — it's strictly read-only.

use anyhow::Result;
use brainiak_core::{
    CompactionMarker, Conversation, ConversationImportRun, ConversationMessage,
    ConversationSource,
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
                    && entry
                        .file_name()
                        .to_string_lossy()
                        .ends_with(".jsonl")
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
                    metadata: if val.as_object().map_or(false, |o| {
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
        .and_then(|s| parse_iso(s));
    let last_ts = messages
        .last()
        .and_then(|m| m.timestamp.as_deref())
        .and_then(|s| parse_iso(s));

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
            timestamp: msg.timestamp.as_deref().and_then(|s| parse_iso(s)),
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

/// Import all available sources for a workspace.
pub fn import_all_sources(
    storage: &Storage,
    workspace_id: &str,
    project_id: Option<&str>,
) -> Result<Vec<ConversationImportResult>> {
    let sources = detect_sources();
    let mut results = Vec::new();

    for src in &sources {
        let path = PathBuf::from(&src.path);
        match import_jsonl_transcript(storage, workspace_id, project_id, &path) {
            Ok(result) => results.push(result),
            Err(e) => {
                eprintln!("Error importing {}: {e}", src.path);
            }
        }
    }

    Ok(results)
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
        } else if low.contains("checkpoint")
            || low.contains("manual checkpoint")
        {
            Some(("checkpoint", "Manual checkpoint"))
        } else if low.contains("handoff")
            || low.contains("handing off")
        {
            Some(("handoff", "Agent handoff"))
        } else if low.contains("context pack")
            || low.contains("context_pack")
        {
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
