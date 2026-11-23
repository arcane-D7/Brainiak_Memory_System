//! knowledge_import handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Knowledge — Import documentation from URL or raw content
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct DocImportBody {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    workspace_id: Option<String>,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default = "default_doc_category")]
    category: String,
    #[serde(default)]
    themes: Vec<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    source: Option<String>,
}

pub(crate) fn default_doc_category() -> String {
    "documentation".to_string()
}

pub(crate) async fn import_documentation(
    State(state): State<SharedState>,
    Json(body): Json<DocImportBody>,
) -> ApiResult<Value> {
    let (text, source, title) = if let Some(ref url_val) = body.url {
        let resp = reqwest::get(url_val).await.map_err(ApiError::from)?;
        let text = resp.text().await.map_err(ApiError::from)?;
        let parsed = reqwest::Url::parse(url_val).ok();
        let default_source = parsed.as_ref().and_then(|u| u.host_str()).unwrap_or("url");
        let default_title = parsed.as_ref().map(|_| url_val.as_str());
        (
            text,
            body.source.unwrap_or_else(|| default_source.to_string()),
            body.title.or_else(|| default_title.map(|s| s.to_string())),
        )
    } else if let Some(ref content) = body.content {
        (
            content.clone(),
            body.source.unwrap_or_else(|| "manual".to_string()),
            body.title,
        )
    } else {
        return Err(ApiError(anyhow::anyhow!("url or content required")));
    };

    let fact_text = if let Some(ref t) = title {
        format!("{}\n{}", t, text)
    } else {
        text
    };

    // S106-002: fact insertion is a domain operation, not a storage bridge.
    let db_path = state.get_storage()?.db_path();
    let ws_id = body.workspace_id.as_deref().unwrap_or("global");
    let id = brainiak_memory::add_fact_db(
        &db_path,
        ws_id,
        body.project_id.as_deref(),
        &fact_text,
        body.themes,
        &body.category,
        None,
        vec![source],
        0.85,
        "public",
        None,
        body.url.as_deref(),
    )?;
    Ok(Json(serde_json::json!({"ok": true, "id": id})))
}
