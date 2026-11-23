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

/// Render a domain fact with exactly the fields the previous `StoredFact`
/// projection exposed, so the response body does not change shape.
fn fact_json(fact: &brainiak_memory::SemanticFact) -> Value {
    json!({
        "id": fact.id,
        "workspace_id": fact.workspace_id,
        "project_id": fact.project_id,
        "fact": fact.fact,
        "themes": fact.themes,
        "category": fact.category,
        "language": fact.language,
        "tags": fact.tags,
        "confidence": confidence_text(fact.confidence),
        "sensitivity": fact.sensitivity,
        "created_at": fact.created_at,
    })
}

/// Keep the decimal text of the old `f64` bridge (0.8, not 0.800000011920929).
fn confidence_text(value: f32) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(value as f64)
}

pub(crate) async fn list_knowledge_facts(
    State(state): State<SharedState>,
    Query(q): Query<KnowledgeQuery>,
) -> ApiResult<Value> {
    // S106-002: listing and counting are domain queries now.
    let db_path = state.get_storage()?.db_path();
    let ws_id = q.workspace_id.as_deref().unwrap_or("global");
    let facts = brainiak_memory::list_facts_db(
        &db_path,
        ws_id,
        q.project_id.as_deref(),
        q.query.as_deref(),
        q.theme.as_deref(),
        q.category.as_deref(),
        q.limit,
        q.offset,
    )?
    .iter()
    .map(fact_json)
    .collect::<Vec<Value>>();
    let total = brainiak_memory::count_facts_db(
        &db_path,
        Some(ws_id),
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
    // S106-002: the domain owns fact insertion. It persists `session_id` and
    // `source_url`, which the old storage bridge accepted but dropped.
    let db_path = state.get_storage()?.db_path();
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
