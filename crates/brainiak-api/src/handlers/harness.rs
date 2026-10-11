//! Harness REST handlers (S79-004, S103-003): run harness sessions, list
//! past sessions, negotiate transport capabilities, and replay persisted
//! lifecycle events from a server-confirmed sequence cursor.
//!
//! Replay contract (S103-003): events are served from
//! `harness_session_events` in sequence order. Reconnect passes the last
//! applied sequence (`from_sequence`); only strictly newer rows are
//! returned. Gaps are reported (`gap: true`), never invented. Re-delivery
//! cannot duplicate tool calls, approvals, mutations, charges, or
//! checkpoints because every replayed event carries the envelope
//! `idempotency_key` and the dashboard dedupes by `(session_id, sequence)`.

use super::super::*;

#[derive(Deserialize)]
pub(crate) struct HarnessRunRequest {
    task: String,
    /// Optional model provider id (default: first configured).
    #[serde(default)]
    provider: Option<String>,
    #[serde(default = "default_max_steps")]
    max_steps: u32,
}

fn default_max_steps() -> u32 {
    15
}

/// POST /api/v1/harness/run — execute a task through the harness loop and
/// return the collected events plus the final summary.
pub(crate) async fn harness_run(
    State(state): State<SharedState>,
    Json(req): Json<HarnessRunRequest>,
) -> ApiResult<Value> {
    eprintln!("[harness] entered");
    let (tx, mut rx) = tokio::sync::mpsc::channel::<brainiak_harness::HarnessEvent>(256);

    // Resolve the model provider via the global pool (a raw Storage::open
    // runs migrate() → write-locks against the server's own connection).
    let providers =
        brainiak_storage::get_storage(&state.base_dir.join("auth.db").to_string_lossy())
            .ok()
            .and_then(|s| {
                s.lock()
                    .ok()
                    .and_then(|guard| guard.list_model_providers().ok())
            })
            .unwrap_or_default();
    eprintln!("[harness] providers loaded: {}", providers.len());
    let stored = match req.provider.as_deref() {
        Some(id) => providers
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| anyhow::anyhow!("provider '{id}' not found"))?,
        None => providers
            .first()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("no model provider configured"))?,
    };
    let model_id = stored.default_model.clone().unwrap_or(stored.id.clone());
    let config = stored_to_provider_config(&stored)
        .ok_or_else(|| anyhow::anyhow!("provider config corrupted"))?;
    let model_client: Arc<dyn brainiak_models::ModelClient> = Arc::from(
        brainiak_models::create_client(config)
            .map_err(|e| anyhow::anyhow!("provider client failed: {e}"))?,
    );

    // Index: REST harness runs start with an empty index (loading the full
    // persisted index.json blocks for minutes on large workspaces — the
    // CLI path indexes the CWD directly instead). Non-indexed tools
    // (terminal, files, memory) are fully functional.
    let index = Arc::new(brainiak_indexer::IndexOutput::default());

    let provider = Arc::new(brainiak_mcp::harness_provider::McpToolProvider::canonical(
        index,
        state.base_dir.join("auth.db").to_string_lossy().to_string(),
    ));

    let harness_config = brainiak_harness::HarnessConfig {
        max_steps: req.max_steps,
        model: Some(model_id),
        ..Default::default()
    };

    // Run the loop and collect events concurrently.
    let collector = tokio::spawn(async move {
        let mut events = Vec::new();
        while let Some(e) = rx.recv().await {
            events.push(e);
        }
        events
    });

    eprintln!("[harness] entering loop");
    let result = {
        // Scoped: the loop (holding a Sender clone) must be dropped before
        // awaiting the collector, or the channel never closes.
        let mut harness =
            brainiak_harness::HarnessLoop::new(provider, model_client, harness_config, tx);
        harness
            .run(&req.task)
            .await
            .map_err(|e| anyhow::anyhow!("harness loop failed: {e}"))?
    };
    eprintln!("[harness] loop finished: {:?}", result.status);
    let events = collector
        .await
        .map_err(|e| anyhow::anyhow!("event collector failed: {e}"))?;
    eprintln!("[harness] events collected: {}", events.len());

    let session_id = {
        // Recover the session id from the first event.
        events
            .first()
            .and_then(|e| match e {
                brainiak_harness::HarnessEvent::TaskStarted { session_id, .. } => {
                    Some(session_id.clone())
                }
                _ => None,
            })
            .unwrap_or_default()
    };

    Ok(Json(json!({
        "session_id": session_id,
        "status": format!("{:?}", result.status).to_lowercase(),
        "summary": result.summary,
        "effort_class": result.effort_class.map(|c| format!("{c:?}").to_lowercase()),
        "usage": {
            "prompt_tokens": result.total_usage.prompt_tokens,
            "completion_tokens": result.total_usage.completion_tokens,
            "steps": result.total_usage.steps,
        },
        "events": events,
    })))
}

/// GET /api/v1/harness/sessions — list persisted harness sessions.
pub(crate) async fn harness_sessions(State(state): State<SharedState>) -> ApiResult<Value> {
    // Read-only session listing from the auth db.
    let db = state.base_dir.join("auth.db");
    let conn =
        rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| anyhow::anyhow!("storage open failed: {e}"))?;

    let sessions: Vec<Value> = {
        let mut stmt = conn
            .prepare(
                "SELECT session_id, task, status, updated_at FROM harness_sessions
                 ORDER BY updated_at DESC LIMIT 50",
            )
            .map_err(|e| anyhow::anyhow!("query failed: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(json!({
                    "session_id": row.get::<_, String>(0)?,
                    "task": row.get::<_, String>(1)?,
                    "status": row.get::<_, String>(2)?,
                    "updated_at": row.get::<_, String>(3)?,
                }))
            })
            .map_err(|e| anyhow::anyhow!("prepare failed: {e}"))?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|e| anyhow::anyhow!("query failed: {e}"))?
    };

    Ok(Json(
        json!({ "count": sessions.len(), "sessions": sessions }),
    ))
}

/// Harness transport protocol version offered by this API build.
pub(crate) const HARNESS_PROTOCOL_VERSION: &str = "1";

/// Declared capabilities of the harness transport (S103-003).
///
/// Must stay in sync with `HarnessProviderSet::standalone` + the dashboard
/// `harnessChatAdapter`: streaming deltas, thinking blocks, tool activity,
/// inline approvals, durable checkpoints, branch restore, modes, cancel,
/// resume from a server-confirmed cursor, and SSE transport.
fn harness_capability_list() -> Vec<&'static str> {
    vec![
        "streaming",
        "thinking",
        "tool_activity",
        "approvals",
        "checkpoints",
        "branch",
        "cancel",
        "resume",
        "sse",
        "mode:ask",
        "mode:plan",
        "mode:build",
        "mode:autopilot",
    ]
}

/// GET /api/v1/harness/capabilities — capability negotiation for the
/// dashboard transport selector (S103-003).
///
/// Returns the protocol version plus the harness capability set. The
/// dashboard intersects this with its own adapter capabilities; when the
/// intersection lacks `cancel` + `resume` (or the protocol version
/// mismatches) it must stay on — or fall back to — gateway mode.
pub(crate) async fn harness_capabilities() -> ApiResult<Value> {
    Ok(Json(json!({
        "transport": "harness",
        "protocol_version": HARNESS_PROTOCOL_VERSION,
        "capabilities": harness_capability_list(),
        "required": ["cancel", "resume"],
        "stream": "/api/v1/harness/sessions/{session_id}/events/stream",
        "events": "/api/v1/harness/sessions/{session_id}/events",
    })))
}

#[derive(Deserialize)]
pub(crate) struct HarnessEventsQuery {
    /// Last server-confirmed sequence the client applied. Only strictly
    /// newer events are returned.
    #[serde(default)]
    from_sequence: i64,
    #[serde(default = "default_events_limit")]
    limit: usize,
}

fn default_events_limit() -> usize {
    200
}

/// GET /api/v1/harness/sessions/{session_id}/events — replay persisted
/// lifecycle events from a server-confirmed cursor (S103-003).
///
/// Response: `{ session_id, from_sequence, last_sequence, gap, events }`
/// where `events` is `[{ seq, event }]` in ascending order and `gap` is true
/// when the first returned seq is not `from_sequence + 1` (the client must
/// treat the gap as missing evidence, never invent the missing events).
/// Unknown `HarnessEvent` variants are preserved verbatim (`event` field),
/// never dropped, so future event kinds stay forward-compatible.
pub(crate) async fn harness_session_events(
    State(state): State<SharedState>,
    Path(session_id): Path<String>,
    Query(query): Query<HarnessEventsQuery>,
) -> ApiResult<Value> {
    if session_id.trim().is_empty() {
        return Err(anyhow::anyhow!("session_id is required").into());
    }
    if query.from_sequence < 0 {
        return Err(anyhow::anyhow!("from_sequence must not be negative").into());
    }
    let limit = query.limit.clamp(1, 1000);
    let db = state.base_dir.join("auth.db");
    let conn =
        rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| anyhow::anyhow!("storage open failed: {e}"))?;
    let rows = brainiak_harness::memory_store::list_session_events_from(
        &conn,
        &session_id,
        query.from_sequence,
        limit,
    )
    .map_err(|e| anyhow::anyhow!("event replay failed: {e}"))?;
    let last_sequence = brainiak_harness::memory_store::last_session_event_seq(&conn, &session_id)
        .map_err(|e| anyhow::anyhow!("event replay failed: {e}"))?;
    let gap = rows
        .first()
        .is_some_and(|(seq, _)| *seq != query.from_sequence + 1);
    let events: Vec<Value> = rows
        .into_iter()
        .map(|(seq, event_json)| {
            let event: Value = serde_json::from_str(&event_json).unwrap_or(Value::Null);
            json!({ "seq": seq, "event": event })
        })
        .collect();
    Ok(Json(json!({
        "session_id": session_id,
        "from_sequence": query.from_sequence,
        "last_sequence": last_sequence,
        "gap": gap,
        "events": events,
    })))
}

/// GET /api/v1/harness/sessions/{session_id}/events/stream — SSE stream of
/// persisted lifecycle events from a server-confirmed cursor (S103-003).
///
/// Same replay contract as the JSON endpoint, framed as `text/event-stream`
/// `data: {json}` lines terminated by `data: [DONE]`. Reconnect passes
/// `from_sequence`; the server only replays strictly newer rows.
pub(crate) async fn harness_session_events_stream(
    State(state): State<SharedState>,
    Path(session_id): Path<String>,
    Query(query): Query<HarnessEventsQuery>,
) -> impl IntoResponse {
    if session_id.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "session_id is required" })),
        )
            .into_response();
    }
    if query.from_sequence < 0 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "from_sequence must not be negative" })),
        )
            .into_response();
    }
    let limit = query.limit.clamp(1, 1000);
    let db = state.base_dir.join("auth.db");
    let conn = match rusqlite::Connection::open_with_flags(
        &db,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) {
        Ok(conn) => conn,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("storage open failed: {e}") })),
            )
                .into_response();
        }
    };
    let rows = match brainiak_harness::memory_store::list_session_events_from(
        &conn,
        &session_id,
        query.from_sequence,
        limit,
    ) {
        Ok(rows) => rows,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("event replay failed: {e}") })),
            )
                .into_response();
        }
    };
    let last_sequence = brainiak_harness::memory_store::last_session_event_seq(&conn, &session_id)
        .unwrap_or(query.from_sequence);
    let gap = rows
        .first()
        .is_some_and(|(seq, _)| *seq != query.from_sequence + 1);
    let mut body = String::new();
    for (seq, event_json) in rows {
        let event: Value = serde_json::from_str(&event_json).unwrap_or(Value::Null);
        let frame = json!({
            "session_id": session_id,
            "seq": seq,
            "last_sequence": last_sequence,
            "gap": gap,
            "event": event,
        });
        body.push_str("data: ");
        body.push_str(&frame.to_string());
        body.push_str("\n\n");
    }
    body.push_str("data: [DONE]\n\n");
    (
        StatusCode::OK,
        [
            ("content-type", "text/event-stream"),
            ("cache-control", "no-cache"),
            (
                "x-harness-last-sequence",
                last_sequence.to_string().as_str(),
            ),
        ],
        body,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::super::super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    async fn harness_test_state() -> (SharedState, String, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let state = AppState::new(dir.path().to_path_buf()).expect("AppState");
        let key = state.api_key.clone();
        (Arc::new(state), key, dir)
    }

    fn harness_bearer(key: &str) -> String {
        format!("Bearer {key}")
    }

    fn seed_session_events(base_dir: &std::path::Path, session_id: &str) {
        let db = base_dir.join("auth.db");
        let conn = rusqlite::Connection::open(&db).expect("open auth.db");
        let now = chrono::Utc::now().to_rfc3339();
        let session = brainiak_harness::memory_store::StoredSession {
            session_id: session_id.to_string(),
            task: "seeded task".to_string(),
            workspace_id: "default".to_string(),
            status: "running".to_string(),
            created_at: now.clone(),
            updated_at: now,
        };
        brainiak_harness::memory_store::save_session(&conn, &session).expect("save session");
        for seq in 1..=3i64 {
            brainiak_harness::memory_store::append_session_event(
                &conn,
                session_id,
                seq,
                &serde_json::json!({ "event": "tool_call_started", "seq": seq }).to_string(),
            )
            .expect("append event");
        }
    }

    #[tokio::test]
    async fn capabilities_advertise_harness_transport() {
        let (state, key, _dir) = harness_test_state().await;
        let app = build_router(state);
        let req = Request::builder()
            .uri("/api/v1/harness/capabilities")
            .header("authorization", harness_bearer(&key))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
        let val: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(val["transport"], "harness");
        assert_eq!(val["protocol_version"], super::HARNESS_PROTOCOL_VERSION);
        let caps: Vec<String> = serde_json::from_value(val["capabilities"].clone()).unwrap();
        for required in ["streaming", "cancel", "resume", "sse", "checkpoints"] {
            assert!(caps.contains(&required.to_string()), "missing {required}");
        }
    }

    #[tokio::test]
    async fn events_replay_from_cursor_without_inventing() {
        let (state, key, _dir) = harness_test_state().await;
        seed_session_events(&state.base_dir, "sess-replay");
        let app = build_router(state.clone());
        // Full replay from cursor 0 → all three rows, ascending.
        let req = Request::builder()
            .uri("/api/v1/harness/sessions/sess-replay/events?from_sequence=0")
            .header("authorization", harness_bearer(&key))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
        let val: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(val["last_sequence"], 3);
        assert_eq!(val["gap"], false);
        assert_eq!(val["events"].as_array().unwrap().len(), 3);
        // Cursor 2 → only seq 3; seq 1-2 are never re-delivered.
        let app2 = build_router(state);
        let req2 = Request::builder()
            .uri("/api/v1/harness/sessions/sess-replay/events?from_sequence=2")
            .header("authorization", harness_bearer(&key))
            .body(Body::empty())
            .unwrap();
        let resp2 = app2.oneshot(req2).await.unwrap();
        assert_eq!(resp2.status(), StatusCode::OK);
        let body2 = axum::body::to_bytes(resp2.into_body(), 65536)
            .await
            .unwrap();
        let val2: serde_json::Value = serde_json::from_slice(&body2).unwrap();
        let events2 = val2["events"].as_array().unwrap();
        assert_eq!(events2.len(), 1);
        assert_eq!(events2[0]["seq"], 3);
    }

    #[tokio::test]
    async fn events_replay_at_tip_returns_empty() {
        let (state, key, _dir) = harness_test_state().await;
        seed_session_events(&state.base_dir, "sess-tip");
        let app = build_router(state);
        let req = Request::builder()
            .uri("/api/v1/harness/sessions/sess-tip/events?from_sequence=3")
            .header("authorization", harness_bearer(&key))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let body = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
        let val: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(val["last_sequence"], 3);
        assert!(val["events"].as_array().unwrap().is_empty());
    }

    #[tokio::test]
    async fn events_stream_replays_frames_then_done() {
        let (state, key, _dir) = harness_test_state().await;
        seed_session_events(&state.base_dir, "sess-stream");
        let app = build_router(state);
        let req = Request::builder()
            .uri("/api/v1/harness/sessions/sess-stream/events/stream?from_sequence=1")
            .header("authorization", harness_bearer(&key))
            .body(Body::empty())
            .unwrap();
        let resp = app.oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        assert_eq!(
            resp.headers()
                .get("content-type")
                .and_then(|v| v.to_str().ok()),
            Some("text/event-stream")
        );
        let body = axum::body::to_bytes(resp.into_body(), 65536).await.unwrap();
        let text = String::from_utf8(body.to_vec()).unwrap();
        // Two frames (seq 2, 3) plus the terminal marker — never more.
        assert_eq!(text.matches("data: ").count(), 3);
        assert!(text.contains("data: [DONE]"));
        assert!(text.contains("\"seq\":2"));
        assert!(text.contains("\"seq\":3"));
        assert!(!text.contains("\"seq\":1"));
    }
}
