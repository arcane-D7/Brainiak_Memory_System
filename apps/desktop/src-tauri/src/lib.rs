use std::sync::Arc;
use tokio::sync::Mutex;

const API_ADDR: &str = "127.0.0.1:7747";

/// Locate `~/.brainiak/` the same way the CLI does.
fn brainiak_home() -> std::path::PathBuf {
    dirs::home_dir()
        .map(|h| h.join(".brainiak"))
        .unwrap_or_else(|| std::path::PathBuf::from(".brainiak"))
}

/// Ensure the standard directory layout exists under `base`.
fn ensure_layout(base: &std::path::Path) {
    for sub in &["global", "workspaces", "logs", "secrets", "audit"] {
        std::fs::create_dir_all(base.join(sub)).ok();
    }
}

/// Start the brainiak REST API server in a background thread.
/// Returns the bearer key so the Tauri window can expose it if needed.
fn start_api_server() -> anyhow::Result<String> {
    let base = brainiak_home();
    ensure_layout(&base);

    let db_path = base.join("auth.db");
    let db_str = db_path
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("invalid db path"))?
        .to_string();

    let storage = brainiak_storage::Storage::open(&db_str)?;
    let api_key = brainiak_api::AppState::load_or_create_api_key(&storage)?;

    let base_clone = base.clone();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
        rt.block_on(async move {
            let state = match brainiak_api::AppState::new(base_clone) {
                Ok(s) => Arc::new(Mutex::new(s)),
                Err(e) => {
                    eprintln!("brainiak-desktop: failed to create AppState: {e}");
                    return;
                }
            };
            eprintln!("brainiak-desktop: API server starting at http://{API_ADDR}");
            if let Err(e) = brainiak_api::serve(state, API_ADDR).await {
                eprintln!("brainiak-desktop: API server error: {e}");
            }
        });
    });

    Ok(api_key)
}

/// Tauri command: return the current API bearer key so the frontend can store
/// it in localStorage without the user having to copy it manually.
#[tauri::command]
fn get_api_key() -> String {
    let base = brainiak_home();
    let db_path = base.join("auth.db");
    let db_str = db_path.to_string_lossy().into_owned();
    brainiak_storage::Storage::open(&db_str)
        .ok()
        .and_then(|s| brainiak_api::AppState::load_or_create_api_key(&s).ok())
        .unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Start the API server before building the Tauri app so the WebView can
    // reach it as soon as the window loads.
    if let Err(e) = start_api_server() {
        eprintln!("brainiak-desktop: API startup warning: {e}");
    }

    // Small pause so the API socket is ready before the WebView fires requests.
    std::thread::sleep(std::time::Duration::from_millis(250));

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![get_api_key])
        .run(tauri::generate_context!())
        .expect("error while running brainiak desktop");
}
