//! conversations handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Conversations API (Phase 8)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub(crate) struct ConversationQuery {
    workspace: Option<String>,
}

pub(crate) async fn list_conversations_api(
    State(state): State<SharedState>,
    Query(q): Query<ConversationQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let ws = q.workspace.as_deref().unwrap_or("");
    let conversations = storage.list_conversations(ws)?;
    Ok(Json(
        serde_json::json!({ "conversations": conversations, "count": conversations.len() }),
    ))
}

#[derive(Deserialize)]
pub(crate) struct ConversationSearchQuery {
    workspace: String,
    query: String,
    #[serde(default = "default_limit")]
    limit: u32,
}

pub(crate) fn default_limit() -> u32 {
    10
}

pub(crate) async fn search_conversations_api(
    State(state): State<SharedState>,
    Query(q): Query<ConversationSearchQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let results = storage.search_conversation_messages(&q.workspace, &q.query, q.limit)?;
    Ok(Json(
        serde_json::json!({ "results": results, "count": results.len() }),
    ))
}

// ----- Conversation Import (Bloco D) -----

#[derive(Deserialize)]
pub(crate) struct ImportQuery {
    workspace: String,
    project_id: Option<String>,
}

/// POST /api/v1/conversations/import
/// Detects & imports all chat history sources for the given workspace.
pub(crate) async fn import_conversations_api(
    State(state): State<SharedState>,
    Query(q): Query<ImportQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let results = brainiak_conversations::import_all_sources(
        &storage,
        &q.workspace,
        q.project_id.as_deref(),
    )?;
    let total: u32 = results.iter().map(|r| r.messages_imported).sum();
    Ok(Json(serde_json::json!({
        "imported": true,
        "sources": results.len(),
        "total_messages": total,
        "results": results,
    })))
}

/// GET /api/v1/conversations/sources
/// Lists detected chat sources (VS Code, Copilot, etc.) without importing.
pub(crate) async fn list_conversation_sources_api(
    State(_state): State<SharedState>,
) -> ApiResult<Value> {
    let sources = brainiak_conversations::detect_sources();
    Ok(Json(serde_json::json!({
        "sources": sources,
        "count": sources.len(),
    })))
}

/// POST /api/v1/conversations/sync-vscode
/// Import VS Code Copilot chatSessions JSONL files into Brainiak storage.
pub(crate) async fn sync_vscode_chats_api(
    State(state): State<SharedState>,
    Query(q): Query<ImportQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let results = brainiak_conversations::import_vscode_chat_sessions(
        &storage,
        &q.workspace,
        q.project_id.as_deref(),
    )?;
    let total: u32 = results.iter().map(|r| r.messages_imported).sum();
    Ok(Json(serde_json::json!({
        "synced": true,
        "sessions": results.len(),
        "total_messages": total,
        "results": results,
    })))
}

/// GET /api/v1/conversations/{conversation_id}/messages
/// List messages for a specific conversation.
#[derive(Deserialize)]
pub(crate) struct MessagesQuery {
    #[serde(default = "default_messages_limit")]
    limit: u32,
}
pub(crate) fn default_messages_limit() -> u32 {
    500
}

pub(crate) async fn list_conversation_messages_api(
    State(state): State<SharedState>,
    Path(conversation_id): Path<String>,
    Query(q): Query<MessagesQuery>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let messages = storage.list_conversation_messages(&conversation_id, q.limit)?;
    Ok(Json(
        serde_json::json!({ "messages": messages, "count": messages.len() }),
    ))
}

// ---------------------------------------------------------------------------
