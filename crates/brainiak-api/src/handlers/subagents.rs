//! subagents handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// Subagents
// ---------------------------------------------------------------------------

pub(crate) async fn list_subagents(
    State(state): State<SharedState>,
) -> ApiResult<Vec<brainiak_subagents::SubagentProfile>> {
    let storage = state.get_storage()?;
    let stored = storage.list_all_subagent_profiles()?;
    let profiles: Vec<brainiak_subagents::SubagentProfile> = stored
        .iter()
        .filter_map(|sp| serde_json::from_str(&sp.profile_json).ok())
        .collect();
    Ok(Json(profiles))
}

#[derive(Deserialize)]
pub(crate) struct CreateSubagentRequest {
    profile: String,
    provider: String,
    workspace: String,
    #[serde(default)]
    install: bool,
}

pub(crate) async fn create_subagent(
    State(state): State<SharedState>,
    Json(req): Json<CreateSubagentRequest>,
) -> ApiResult<brainiak_subagents::SubagentProfile> {
    let storage = state.get_storage()?;
    let profile = brainiak_subagents::generate_profile(
        &req.profile,
        &req.provider,
        &req.workspace,
        brainiak_subagents::ModelStrategy::PreferFreeOrIncluded,
    );
    let now = Utc::now().to_rfc3339();
    let profile_json = serde_json::to_string(&profile)?;
    storage.save_subagent_profile(&brainiak_storage::StoredSubagentProfile {
        id: profile.id.clone(),
        provider_kind: req.provider.clone(),
        workspace_id: req.workspace.clone(),
        profile_json,
        created_at: now.clone(),
        updated_at: now,
    })?;

    if req.install {
        let ws_roots = storage.list_workspaces()?;
        if let Some(ws) = ws_roots.iter().find(|w| w.id == req.workspace)
            && let Some(root) = ws.roots.first()
        {
            brainiak_subagents::install_profile(&profile, std::path::Path::new(root), false)?;
        }
    }

    Ok(Json(profile))
}

// ---------------------------------------------------------------------------
