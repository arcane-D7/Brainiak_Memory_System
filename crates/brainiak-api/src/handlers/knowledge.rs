//! knowledge handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Knowledge — List / Search Global Knowledge facts
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct KnowledgeQuery {
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    theme: Option<String>,
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    category: Option<String>,
    #[serde(default = "default_knowledge_limit")]
    limit: usize,
    #[serde(default)]
    offset: usize,
}

pub(crate) fn default_knowledge_limit() -> usize {
    50
}

pub(crate) async fn list_knowledge_facts(
    State(state): State<SharedState>,
    Query(q): Query<KnowledgeQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let ws_id = q.workspace_id.as_deref().unwrap_or("global");
    let facts = storage.list_facts(
        ws_id,
        q.project_id.as_deref(),
        q.query.as_deref(),
        q.theme.as_deref(),
        q.category.as_deref(),
        q.limit,
        q.offset,
    )?;
    let total = storage.count_facts(
        ws_id,
        q.project_id.as_deref(),
        q.query.as_deref(),
        q.theme.as_deref(),
        q.category.as_deref(),
    )?;
    Ok(Json(serde_json::json!({
        "facts": facts,
        "total": total,
        "limit": q.limit,
        "offset": q.offset,
    })))
}

/// POST /api/v1/knowledge — manually add a fact to the knowledge base
#[derive(Deserialize)]
pub(crate) struct CreateFactBody {
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    project_id: Option<String>,
    fact: String,
    #[serde(default)]
    themes: Vec<String>,
    #[serde(default = "default_category")]
    category: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default = "default_confidence")]
    confidence: f64,
    #[serde(default = "default_fact_sensitivity")]
    sensitivity: String,
    #[serde(default)]
    session_id: Option<String>,
    #[serde(default)]
    source_url: Option<String>,
}
pub(crate) fn default_category() -> String {
    "general".to_string()
}
pub(crate) fn default_confidence() -> f64 {
    0.8
}
pub(crate) fn default_fact_sensitivity() -> String {
    "public".to_string()
}

pub(crate) async fn create_knowledge_fact(
    State(state): State<SharedState>,
    Json(body): Json<CreateFactBody>,
) -> ApiResult<Value> {
    let db_path = {
        state
            .base_dir
            .join("auth.db")
            .to_string_lossy()
            .into_owned()
    };
    let ws_id = body.workspace_id.as_deref().unwrap_or("global");
    let id = brainiak_memory::add_fact_db(
        &db_path,
        ws_id,
        body.project_id.as_deref(),
        &body.fact,
        body.themes,
        &body.category,
        body.language.as_deref(),
        body.tags,
        body.confidence,
        &body.sensitivity,
        body.session_id.as_deref(),
        body.source_url.as_deref(),
    )?;
    Ok(Json(serde_json::json!({"ok": true, "id": id})))
}

// ---------------------------------------------------------------------------
