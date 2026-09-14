//! Harness REST handlers — power the `@brainiak` VS Code chat participant
//! (S79-004): start a harness session and list past sessions.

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
