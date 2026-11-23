//! S106-002/P5: contract of the two memory endpoints after the bridges
//! `record_event` / `search_workspace_episodes` moved to the domain.
//!
//! Both endpoints are exercised over HTTP (router + auth middleware), so the
//! JSON the client sees is the one produced by `brainiak_memory`.

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use brainiak_api::{AppState, SharedState};
use std::sync::Arc;
use tower::ServiceExt;

fn test_state() -> (SharedState, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::new(dir.path().to_path_buf()).unwrap();
    (Arc::new(state), dir)
}

fn get(path: &str, token: &str) -> Request<Body> {
    Request::builder()
        .uri(path)
        .method("GET")
        .header("Authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

fn post_json(path: &str, body: serde_json::Value, token: &str) -> Request<Body> {
    Request::builder()
        .uri(path)
        .method("POST")
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {token}"))
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn body_json(response: axum::response::Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// `POST /api/v1/memory/{ws}/record` returns the same envelope as before and
/// stores the payload JSON byte for byte (the bridge inserted the request
/// JSON string, the domain inserts `Value::to_string()` of the same object).
#[tokio::test]
async fn record_memory_endpoint_keeps_response_and_payload_shape() {
    let (state, _dir) = test_state();
    let token = state.api_key.clone();
    let db_path = state.base_dir.join("auth.db");
    let router = brainiak_api::build_router(state);

    let response = router
        .oneshot(post_json(
            "/api/v1/memory/ws-p5/record",
            serde_json::json!({ "content": "endpoint parity check" }),
            &token,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json = body_json(response).await;

    let event_id = json
        .get("event_id")
        .and_then(|v| v.as_str())
        .expect("event_id must be a string");
    assert!(event_id.starts_with("evt_"), "unexpected id: {event_id}");
    assert_eq!(
        json.get("workspace_id").and_then(|v| v.as_str()),
        Some("ws-p5")
    );
    // Exactly two keys, as before.
    assert_eq!(json.as_object().unwrap().len(), 2);

    // The row is really there, with the payload as compact JSON and the
    // defaults the handler always used (event_type agent.event, source api).
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    let (payload, event_type, source, sensitivity): (String, String, String, String) = conn
        .query_row(
            "SELECT payload, event_type, source, sensitivity FROM memory_raw_events WHERE id=?1",
            [event_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert_eq!(payload, "{\"content\":\"endpoint parity check\"}");
    assert_eq!(event_type, "agent.event");
    assert_eq!(source, "api");
    assert_eq!(sensitivity, "internal");
}

/// `GET /api/v1/memory/{ws}/episodes` returns `{ episodes, count }` with the
/// same eight fields per episode that `StoredEpisode` used to serialize.
#[tokio::test]
async fn list_memory_episodes_endpoint_keeps_json_shape() {
    let (state, _dir) = test_state();
    let token = state.api_key.clone();
    let db_path = state.base_dir.join("auth.db");

    // Seed one episode through the domain (same function the handler calls).
    brainiak_memory::create_episode_db(
        db_path.to_str().unwrap(),
        "ws-p5",
        "parity smoke test",
        "search me",
        vec!["parity".to_string()],
        "internal",
    )
    .unwrap();

    let router = brainiak_api::build_router(state);

    // Empty query: no filter, no episodes yet outside the seeded workspace.
    let response = router
        .clone()
        .oneshot(get("/api/v1/memory/other-ws/episodes?limit=50", &token))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let empty = body_json(response).await;
    assert_eq!(empty.get("count").and_then(|v| v.as_u64()), Some(0));
    assert_eq!(empty["episodes"].as_array().map(|a| a.len()), Some(0));

    let response = router
        .oneshot(get("/api/v1/memory/ws-p5/episodes?q=parity", &token))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let json = body_json(response).await;
    assert_eq!(json.get("count").and_then(|v| v.as_u64()), Some(1));

    let episode = &json["episodes"][0];
    let mut keys: Vec<String> = episode
        .as_object()
        .expect("episode must be a JSON object")
        .keys()
        .cloned()
        .collect();
    keys.sort();
    assert_eq!(
        keys.join(","),
        "created_at,id,related_events,sensitivity,summary,themes,title,workspace_id"
    );
    assert_eq!(episode["workspace_id"], "ws-p5");
    assert_eq!(episode["title"], "parity smoke test");
    assert_eq!(episode["summary"], "search me");
    assert_eq!(episode["themes"], serde_json::json!(["parity"]));
    assert_eq!(episode["related_events"], serde_json::json!([]));
    assert_eq!(episode["sensitivity"], "internal");
}
