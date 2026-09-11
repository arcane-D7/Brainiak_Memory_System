//! settings handlers — extracted from lib.rs (modularity audit 2026-09-11).

use super::super::*;
// ---------------------------------------------------------------------------
// Settings — key-value store for dashboard configuration
// ---------------------------------------------------------------------------

pub(crate) async fn get_settings(State(state): State<SharedState>) -> ApiResult<Value> {
    let storage = state.get_storage()?;
    let keys = [
        "setting.startup_mode",
        "setting.terminal_app",
        "setting.theme",
        "setting.embedding_provider",
        "setting.embedding_model",
        "setting.backup_schedule",
        "setting.tray_enabled",
        "setting.password_hash",
    ];
    let mut map = serde_json::Map::new();
    for key in &keys {
        if let Ok(Some(val)) = storage.get_config(key) {
            // Never expose the password hash
            if *key == "setting.password_hash" {
                map.insert("password_set".to_string(), json!(true));
            } else {
                let short_key = key.strip_prefix("setting.").unwrap_or(key);
                map.insert(short_key.to_string(), json!(val));
            }
        }
    }
    if !map.contains_key("password_set") {
        map.insert("password_set".to_string(), json!(false));
    }
    Ok(Json(Value::Object(map)))
}

#[derive(Deserialize)]
pub(crate) struct SaveSettingsRequest {
    startup_mode: Option<String>,
    terminal_app: Option<String>,
    #[allow(dead_code)]
    theme: Option<String>,
    backup_schedule: Option<String>,
    tray_enabled: Option<bool>,
    new_password: Option<String>,
    current_password: Option<String>,
}

pub(crate) async fn save_settings(
    State(state): State<SharedState>,
    Json(req): Json<SaveSettingsRequest>,
) -> ApiResult<Value> {
    let storage = state.get_storage()?;

    // Handle password change separately — require current password if one is set.
    if let Some(ref new_pw) = req.new_password {
        let existing_hash = storage.get_config("setting.password_hash").ok().flatten();
        if let Some(ref hash) = existing_hash {
            let current = req.current_password.as_deref().unwrap_or("");
            if !verify_password(current, hash).map_err(ApiError::from)? {
                return Err(ApiError(anyhow::anyhow!("incorrect current password")));
            }
        }
        let new_hash = hash_password(new_pw).map_err(ApiError::from)?;
        storage.put_config("setting.password_hash", &new_hash)?;
    }

    if let Some(ref v) = req.startup_mode {
        storage.put_config("setting.startup_mode", v)?;
    }
    if let Some(ref v) = req.terminal_app {
        storage.put_config("setting.terminal_app", v)?;
    }
    if let Some(ref v) = req.backup_schedule {
        storage.put_config("setting.backup_schedule", v)?;
    }
    if let Some(v) = req.tray_enabled {
        storage.put_config("setting.tray_enabled", if v { "true" } else { "false" })?;
    }

    Ok(Json(serde_json::json!({ "ok": true })))
}
