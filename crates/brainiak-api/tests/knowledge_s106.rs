//! S106-002 contract tests: the knowledge surface keeps its HTTP shape while
//! the logic lives in `brainiak_memory` instead of the storage handle.
//!
//! Covers:
//! - P2: duplicate discovery/merge and per-record deletion through the domain.
//! - P3: `session_id` and `source_url` must survive a fact creation (the old
//!   storage bridge dropped both).
//! - P4: pagination contract (`limit`/`offset`/`total`) of the facts listing.
//! - P6: frozen JSON of `GET /api/v1/ops/knowledge/audit`.

use anyhow::Result;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use brainiak_api::{AppState, SharedState};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

/// Fresh test AppState backed by a temporary directory (real file DB).
fn test_state() -> Result<SharedState> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    // Leak the temp dir so the SQLite file outlives this helper; the OS
    // reclaims it when the test process exits.
    std::mem::forget(dir);
    let state = AppState::new(path)?;
    Ok(Arc::new(state))
}

fn get(path: &str, token: &str) -> Request<Body> {
    Request::builder()
        .uri(path)
        .method("GET")
        .header("Authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

fn post_json(path: &str, body: Value, token: &str) -> Request<Body> {
    Request::builder()
        .uri(path)
        .method("POST")
        .header("Content-Type", "application/json")
        .header("Authorization", format!("Bearer {token}"))
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn delete(path: &str, token: &str) -> Request<Body> {
    Request::builder()
        .uri(path)
        .method("DELETE")
        .header("Authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

async fn call(router: axum::Router, req: Request<Body>) -> (StatusCode, Value) {
    let response = router.oneshot(req).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

/// Create a fact through the HTTP surface and return its id.
async fn add_fact(
    router: axum::Router,
    token: &str,
    fact: &str,
    themes: Value,
    category: &str,
) -> String {
    let (status, body) = call(
        router,
        post_json(
            "/api/v1/knowledge",
            json!({
                "workspace_id": "global",
                "fact": fact,
                "themes": themes,
                "category": category,
            }),
            token,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "create fact failed: {body}");
    body["id"].as_str().unwrap().to_string()
}

// ---------------------------------------------------------------------------
// P2: dedup and per-record deletion via the domain
// ---------------------------------------------------------------------------

#[tokio::test]
async fn p2_dedup_reports_groups_and_merge_deletes_via_domain() {
    let state = test_state().unwrap();
    let token = state.api_key.clone();
    let router = brainiak_api::build_router(state.clone());

    let first = add_fact(router.clone(), &token, "same text", json!([]), "general").await;
    let second = add_fact(router.clone(), &token, "same text", json!([]), "general").await;

    let (status, body) = call(
        router.clone(),
        get("/api/v1/knowledge/dedup/find?workspace=global", &token),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["group_count"], json!(1), "one duplicate group: {body}");
    let group = &body["duplicate_groups"][0];
    assert_eq!(group["ids"].as_array().unwrap().len(), 2);
    assert_eq!(group["fact_text"], json!("same text"));
    // The domain stores confidence as f32; the wire value must not change.
    assert_eq!(group["items"][0]["confidence"], json!(0.8), "got {body}");

    let (status, body) = call(
        router.clone(),
        post_json(
            "/api/v1/knowledge/dedup/merge",
            json!({
                "workspace": "global",
                "keep_id": first,
                "merge_ids": [second],
            }),
            &token,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "merge failed: {body}");
    assert_eq!(body, json!({"ok": true, "merged": 1}));

    let (_, body) = call(router, get("/api/v1/knowledge?workspace_id=global", &token)).await;
    assert_eq!(body["total"], json!(1), "one fact left after merge: {body}");
}

#[tokio::test]
async fn p2_delete_fact_removes_the_row() {
    let state = test_state().unwrap();
    let token = state.api_key.clone();
    let router = brainiak_api::build_router(state.clone());

    let id = add_fact(
        router.clone(),
        &token,
        "to be deleted",
        json!(["x"]),
        "general",
    )
    .await;

    let (status, body) = call(
        router.clone(),
        delete(
            &format!("/api/v1/workspaces/global/memory/facts/{id}"),
            &token,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "delete failed: {body}");
    assert_eq!(body, json!({"deleted": true}));

    let (_, body) = call(router, get("/api/v1/knowledge?workspace_id=global", &token)).await;
    assert_eq!(body["total"], json!(0), "row still present: {body}");
}

// ---------------------------------------------------------------------------
// P3: fact provenance is persisted (session_id + source_url)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn p3_create_fact_persists_session_id_and_source_url() {
    let state = test_state().unwrap();
    let token = state.api_key.clone();
    let router = brainiak_api::build_router(state.clone());

    let (status, body) = call(
        router,
        post_json(
            "/api/v1/knowledge",
            json!({
                "workspace_id": "global",
                "fact": "provenance fact",
                "themes": ["a"],
                "category": "general",
                "session_id": "sess-123",
                "source_url": "https://example.com/doc",
            }),
            &token,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "create failed: {body}");
    let id = body["id"].as_str().unwrap().to_string();

    let storage = state.get_storage().unwrap();
    let rows: Vec<(Option<String>, Option<String>)> = storage
        .query_map(
            &format!("SELECT session_id, source_url FROM memory_facts WHERE id='{id}'"),
            &[],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(rows.len(), 1, "fact row missing for id {id}");
    assert_eq!(
        rows[0].0.as_deref(),
        Some("sess-123"),
        "session_id was dropped"
    );
    assert_eq!(
        rows[0].1.as_deref(),
        Some("https://example.com/doc"),
        "source_url was dropped"
    );
}

// ---------------------------------------------------------------------------
// P4: pagination contract of the facts listing
// ---------------------------------------------------------------------------

#[tokio::test]
async fn p4_list_facts_pagination_contract() {
    let state = test_state().unwrap();
    let token = state.api_key.clone();
    let router = brainiak_api::build_router(state.clone());

    let mut ids = Vec::new();
    for i in 0..5 {
        ids.push(
            add_fact(
                router.clone(),
                &token,
                &format!("fact {i}"),
                json!(["paging"]),
                "general",
            )
            .await,
        );
    }

    let (status, body) = call(
        router.clone(),
        get(
            "/api/v1/knowledge?workspace_id=global&limit=2&offset=2",
            &token,
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["limit"], json!(2));
    assert_eq!(body["offset"], json!(2));
    assert_eq!(body["total"], json!(5), "total must ignore pagination");
    assert_eq!(body["facts"].as_array().unwrap().len(), 2);

    // Walking the pages must return every fact exactly once.
    let mut seen: Vec<String> = Vec::new();
    for offset in [0, 2, 4] {
        let (_, page) = call(
            router.clone(),
            get(
                &format!("/api/v1/knowledge?workspace_id=global&limit=2&offset={offset}"),
                &token,
            ),
        )
        .await;
        for fact in page["facts"].as_array().unwrap() {
            seen.push(fact["id"].as_str().unwrap().to_string());
        }
    }
    seen.sort();
    ids.sort();
    assert_eq!(seen, ids, "paged union must equal the full set");
}

// ---------------------------------------------------------------------------
// P6: frozen JSON of the knowledge audit endpoint
// ---------------------------------------------------------------------------

#[tokio::test]
async fn p6_knowledge_audit_json_is_frozen() {
    let state = test_state().unwrap();
    let token = state.api_key.clone();
    let router = brainiak_api::build_router(state.clone());

    add_fact(router.clone(), &token, "dup", json!([]), "general").await;
    add_fact(router.clone(), &token, "dup", json!([]), "general").await;
    add_fact(router.clone(), &token, "unique", json!(["a"]), "general").await;

    let (status, body) = call(router, get("/api/v1/ops/knowledge/audit", &token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({
            "total_facts": 3,
            "facts_without_themes": 2,
            "facts_without_workspace": 0,
            "duplicate_facts": 1,
            "categories": [{"category": "general", "count": 3}],
        })
    );
}
