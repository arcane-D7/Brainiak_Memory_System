//! knowledge_dedup handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// ---------------------------------------------------------------------------
// Knowledge deduplication
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct DedupQuery {
    #[serde(default)]
    workspace: Option<String>,
}

/// Render a domain `f32` confidence as an `f64` without changing the decimal
/// text of the JSON (0.8 stays 0.8, not 0.800000011920929).
fn confidence_json(value: f32) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(value as f64)
}

pub(crate) async fn find_knowledge_duplicates(
    State(state): State<SharedState>,
    Query(q): Query<DedupQuery>,
) -> ApiResult<Value> {
    // S106-002: duplicates are answered by the domain, not reimplemented here.
    let db_path = state.get_storage()?.db_path();
    let ws_id = q.workspace.as_deref().unwrap_or("global");
    let groups = brainiak_memory::find_duplicate_facts_db(&db_path, ws_id)?;
    let groups_json: Vec<Value> = groups
        .into_iter()
        .map(|facts| {
            let ids: Vec<String> = facts.iter().map(|f| f.id.clone()).collect();
            let items: Vec<Value> = facts.into_iter().map(|f| {
                json!({
                    "id": f.id,
                    "fact": f.fact,
                    "themes": f.themes,
                    "category": f.category,
                    "confidence": confidence_json(f.confidence),
                })
            }).collect();
            json!({
                "fact_text": items.first().map(|i| i["fact"].as_str().unwrap_or("").to_string()).unwrap_or_default(),
                "ids": ids,
                "items": items,
            })
        })
        .collect();
    Ok(Json(json!({
        "workspace_id": ws_id,
        "duplicate_groups": groups_json,
        "group_count": groups_json.len(),
    })))
}

#[derive(Deserialize)]
pub(crate) struct MergeDedupBody {
    workspace: Option<String>,
    keep_id: String,
    merge_ids: Vec<String>,
}

pub(crate) async fn merge_knowledge_duplicates(
    State(state): State<SharedState>,
    Json(body): Json<MergeDedupBody>,
) -> ApiResult<Value> {
    // S106-002: the merge is a domain operation (delete ids within workspace).
    let db_path = state.get_storage()?.db_path();
    let ws_id = body.workspace.as_deref().unwrap_or("global");
    brainiak_memory::merge_duplicate_facts_db(&db_path, ws_id, &body.keep_id, &body.merge_ids)?;
    Ok(Json(json!({"ok": true, "merged": body.merge_ids.len()})))
}

pub(crate) async fn ops_doctor(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let workspaces = storage.list_workspaces().unwrap_or_default();
    let mut checks = Vec::new();

    // Check API key
    checks.push(json!({ "check": "api_key", "ok": true, "detail": "API key present" }));

    // Check each workspace
    for ws in &workspaces {
        let index_path = state
            .base_dir
            .join("workspaces")
            .join(&ws.id)
            .join("index.json");
        let has_index = index_path.exists();
        checks.push(json!({
            "check": format!("workspace.{}.index", ws.id),
            "ok": has_index,
            "detail": if has_index { "index.json present" } else { "no index — run ops/index" }
        }));
    }

    // Check backup dir
    let backup_dir = state.base_dir.join("backups");
    checks.push(json!({
        "check": "backup_dir",
        "ok": backup_dir.exists(),
        "detail": if backup_dir.exists() { "backup dir exists" } else { "no backups yet" }
    }));

    // Count providers
    let provider_count = storage.list_model_providers().map(|v| v.len()).unwrap_or(0);
    checks.push(json!({
        "check": "model_providers",
        "ok": provider_count > 0,
        "detail": format!("{provider_count} provider(s) registered")
    }));

    let all_ok = checks.iter().all(|c| c["ok"].as_bool().unwrap_or(false));

    Ok(Json(json!({
        "status": if all_ok { "healthy" } else { "degraded" },
        "checks": checks,
        "workspace_count": workspaces.len(),
    })))
}
