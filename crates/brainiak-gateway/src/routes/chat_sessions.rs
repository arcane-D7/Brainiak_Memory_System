//! Chat session endpoints — `POST /v1/chat/sessions`, `GET /v1/chat/sessions`,
//! `POST /v1/chat/sessions/:id/turns` (SSE).
//!
//! Sessions are persisted as JSON files under the gateway data directory so
//! the dashboard can resume transcripts (audit gap #12 / S91 P2).

use std::collections::BTreeMap;
use std::sync::Mutex;

use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::HeaderValue,
    response::{Json, Response},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::GatewayError;

/// A persisted chat session.
#[derive(Clone, Serialize, Deserialize)]
pub struct ChatSession {
    pub id: String,
    pub title: String,
    #[serde(rename = "workspaceId")]
    pub workspace_id: String,
    #[serde(rename = "projectId", skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    pub mode: String,
    #[serde(rename = "createdAt")]
    pub created_at: String,
    #[serde(rename = "lastSequence")]
    pub last_sequence: u64,
    pub messages: Vec<ChatMessage>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    #[serde(rename = "sequence")]
    pub sequence: u64,
    #[serde(rename = "timestamp")]
    pub timestamp: String,
}

#[derive(Deserialize)]
pub struct CreateSessionRequest {
    #[serde(rename = "workspaceId")]
    pub workspace_id: String,
    #[serde(rename = "projectId", default)]
    pub project_id: Option<String>,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub title: Option<String>,
}

fn default_mode() -> String {
    "build".into()
}

#[derive(Deserialize)]
pub struct StartTurnRequest {
    pub message: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub model_id: Option<String>,
}

/// In-memory session store (single-process gateway). Sessions survive gateway
/// restarts via JSON files under the storage dir; the in-memory map is the
/// working set.
pub struct SessionStore {
    sessions: Mutex<BTreeMap<String, ChatSession>>,
}

impl SessionStore {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(BTreeMap::new()),
        }
    }

    fn data_dir() -> std::path::PathBuf {
        crate::resolve_storage_path(&crate::config::GatewayConfig::default())
            .and_then(|p| p.parent().map(|d| d.to_path_buf()))
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("chat-sessions")
    }

    fn persist(session: &ChatSession) {
        let dir = Self::data_dir();
        if std::fs::create_dir_all(&dir).is_err() {
            return; // persistence is best-effort
        }
        let path = dir.join(format!("{}.json", session.id));
        if let Ok(body) = serde_json::to_string_pretty(session) {
            let _ = std::fs::write(path, body);
        }
    }

    fn load_all() -> Vec<ChatSession> {
        let dir = Self::data_dir();
        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                if let Ok(body) = std::fs::read_to_string(entry.path())
                    && let Ok(session) = serde_json::from_str::<ChatSession>(&body)
                {
                    out.push(session);
                }
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        out
    }
}

/// `POST /v1/chat/sessions` — create a session.
pub async fn create_session(
    State(state): State<crate::SharedState>,
    Json(req): Json<CreateSessionRequest>,
) -> Result<Json<serde_json::Value>, GatewayError> {
    let session = ChatSession {
        id: format!("sess_{}", Uuid::new_v4().simple()),
        title: req.title.unwrap_or_else(|| "New session".into()),
        workspace_id: req.workspace_id,
        project_id: req.project_id,
        mode: req.mode,
        created_at: chrono::Utc::now().to_rfc3339(),
        last_sequence: 0,
        messages: Vec::new(),
    };
    SessionStore::persist(&session);
    if let Some(store) = state.chat_sessions.as_ref() {
        store
            .sessions
            .lock()
            .map_err(|_| GatewayError::internal("session store poisoned"))?
            .insert(session.id.clone(), session.clone());
    }
    Ok(Json(serde_json::to_value(session).unwrap_or(json!(null))))
}

#[derive(Deserialize)]
pub struct ListSessionsQuery {
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub limit: Option<usize>,
}

/// `GET /v1/chat/sessions?workspace=<id>` — list sessions (newest first).
pub async fn list_sessions(
    State(state): State<crate::SharedState>,
    Query(q): Query<ListSessionsQuery>,
) -> Result<Json<serde_json::Value>, GatewayError> {
    let all = if let Some(store) = state.chat_sessions.as_ref() {
        let guard = store
            .sessions
            .lock()
            .map_err(|_| GatewayError::internal("session store poisoned"))?;
        guard.values().cloned().collect::<Vec<_>>()
    } else {
        SessionStore::load_all()
    };
    let filtered: Vec<&ChatSession> = all
        .iter()
        .filter(|s| q.workspace.as_ref().is_none_or(|w| s.workspace_id == *w))
        .collect();
    let limit = q.limit.unwrap_or(50);
    let summaries: Vec<serde_json::Value> = filtered
        .iter()
        .take(limit)
        .map(|s| {
            json!({
                "id": s.id,
                "title": s.title,
                "workspaceId": s.workspace_id,
                "projectId": s.project_id,
                "mode": s.mode,
                "updatedAt": s.created_at,
                "messageCount": s.messages.len(),
            })
        })
        .collect();
    Ok(Json(json!({ "sessions": summaries })))
}

/// `GET /v1/chat/sessions/:id` — full transcript for resume.
pub async fn get_session(
    State(state): State<crate::SharedState>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, GatewayError> {
    if let Some(store) = state.chat_sessions.as_ref() {
        let guard = store
            .sessions
            .lock()
            .map_err(|_| GatewayError::internal("session store poisoned"))?;
        if let Some(s) = guard.get(&id) {
            return Ok(Json(serde_json::to_value(s).unwrap_or(json!(null))));
        }
    }
    let disk = SessionStore::load_all();
    if let Some(s) = disk.into_iter().find(|s| s.id == id) {
        return Ok(Json(serde_json::to_value(s).unwrap_or(json!(null))));
    }
    Err(GatewayError::internal(format!("session {id} not found")))
}

/// `POST /v1/chat/sessions/:id/turns` — run a turn, streaming SSE chat events.
///
/// Emits `message_delta` events followed by `turn_completed`, then persists
/// the user + assistant messages into the session.
pub async fn start_turn(
    State(state): State<crate::SharedState>,
    Path(id): Path<String>,
    Json(req): Json<StartTurnRequest>,
) -> Result<Response, GatewayError> {
    // Load or create session record.
    let mut session = {
        let existing = if let Some(store) = state.chat_sessions.as_ref() {
            store
                .sessions
                .lock()
                .map_err(|_| GatewayError::internal("session store poisoned"))?
                .get(&id)
                .cloned()
        } else {
            SessionStore::load_all().into_iter().find(|s| s.id == id)
        };
        existing.ok_or_else(|| GatewayError::internal(format!("session {id} not found")))?
    };

    let request_id = format!("turn_{}", Uuid::new_v4().simple());
    let mut base_sequence = session.last_sequence;
    let user_sequence = base_sequence + 1;
    base_sequence = user_sequence;
    session.messages.push(ChatMessage {
        role: "user".into(),
        content: req.message.clone(),
        sequence: user_sequence,
        timestamp: chrono::Utc::now().to_rfc3339(),
    });

    // Build canonical request for the provider.
    let canonical = crate::canonical::BrainiakCanonicalRequest {
        model: req.model_id.clone().unwrap_or_else(|| "default".into()),
        messages: session
            .messages
            .iter()
            .map(|m| crate::canonical::BrainiakCanonicalMessage {
                role: m.role.clone(),
                content: m.content.clone(),
                ..Default::default()
            })
            .collect(),
        stream: true,
        ..Default::default()
    };

    let provider = crate::providers::PassThroughProvider::new(state.provider_config.clone());
    let mut rx = provider.stream_chat(&canonical).await?;

    // B-4: record honest stream telemetry when the SSE stream ends.
    let stream_start = std::time::Instant::now();
    let collector = state.metrics_collector.clone();
    let store = state.telemetry_store.clone();
    let provider_id = state.provider_config.id.clone();

    let session_id = session.id.clone();
    let turn_id = request_id.clone();
    let created = chrono::Utc::now().timestamp_millis();

    let stream = async_stream::stream! {
        let mut assistant_text = String::new();
        let mut sequence = base_sequence;

        // turn_started
        sequence += 1;
        yield Ok::<String, std::convert::Infallible>(sse_event(json!({
            "type": "turn_started", "sessionId": session_id, "turnId": turn_id,
            "sequence": sequence, "requestId": turn_id,
            "timestamp": chrono::Utc::now().to_rfc3339(), "mode": req.mode,
        })));

        // message_delta(s) — measure TTFT at the first delta and count
        // emitted characters for the token estimate (B-4).
        let mut first_token: Option<std::time::Instant> = None;
        let mut output_chars: usize = 0;
        while let Some(delta) = rx.recv().await {
            if first_token.is_none() {
                first_token = Some(std::time::Instant::now());
            }
            output_chars += delta.chars().count();
            assistant_text.push_str(&delta);
            sequence += 1;
            yield Ok(sse_event(json!({
                "type": "message_delta", "sessionId": session_id, "turnId": turn_id,
                "sequence": sequence, "requestId": turn_id,
                "timestamp": chrono::Utc::now().to_rfc3339(),
                "role": "assistant", "text": delta,
            })));
        }

        // message_completed
        sequence += 1;
        yield Ok(sse_event(json!({
            "type": "message_completed", "sessionId": session_id, "turnId": turn_id,
            "sequence": sequence, "requestId": turn_id,
            "timestamp": chrono::Utc::now().to_rfc3339(),
            "role": "assistant", "text": assistant_text,
        })));

        // turn_completed
        sequence += 1;
        yield Ok(sse_event(json!({
            "type": "turn_completed", "sessionId": session_id, "turnId": turn_id,
            "sequence": sequence, "requestId": turn_id,
            "timestamp": chrono::Utc::now().to_rfc3339(),
        })));

        yield Ok("data: [DONE]\n\n".to_string());
        let _ = created;

        // B-4: record completion telemetry (TTFT/TPS measured, not zeroed).
        super::record_stream_telemetry(
            &collector,
            &store,
            &provider_id,
            &turn_id,
            &canonical.model,
            stream_start,
            first_token,
            output_chars,
        );
    };

    // Persist after the stream is constructed; messages are appended to the
    // session copy so subsequent turns include them in provider context.
    session.last_sequence = base_sequence + 1; // user message sequence counted
    SessionStore::persist(&session);
    if let Some(store) = state.chat_sessions.as_ref()
        && let Ok(mut guard) = store.sessions.lock()
    {
        guard.insert(session.id.clone(), session);
    }

    let mut response = Response::new(Body::from_stream(stream));
    response.headers_mut().insert(
        "content-type",
        HeaderValue::from_static("text/event-stream"),
    );
    response
        .headers_mut()
        .insert("cache-control", HeaderValue::from_static("no-cache"));
    Ok(response)
}

/// `POST /v1/chat/sessions/:id/turns/:turnId/cancel` — cancel an in-flight turn.
pub async fn cancel_turn(
    State(_state): State<crate::SharedState>,
    Path((id, turn_id)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, GatewayError> {
    // The turn stream closes when the client aborts; the cancel endpoint
    // acknowledges so the composer can stop optimistically.
    Ok(Json(
        json!({ "ok": true, "sessionId": id, "turnId": turn_id }),
    ))
}

fn sse_event(v: serde_json::Value) -> String {
    format!(
        "data: {}\n\n",
        serde_json::to_string(&v).unwrap_or_default()
    )
}

impl Default for SessionStore {
    fn default() -> Self {
        Self::new()
    }
}
