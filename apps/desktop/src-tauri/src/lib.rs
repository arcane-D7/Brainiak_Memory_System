use std::sync::Arc;
use tokio::sync::Mutex;
use tauri::{
    Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

const API_ADDR: &str = "127.0.0.1:7748";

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
/// The thread lives for the lifetime of the process — closing the window does
/// NOT stop the server; only "Quit" from the tray menu does.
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

/// Poll the API address until it accepts TCP connections or timeout (5 s).
fn wait_for_api_ready() {
    for _ in 0..50 {
        if std::net::TcpStream::connect(API_ADDR).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    eprintln!("brainiak-desktop: API did not become ready within 5 s");
}

/// Tauri command: return the current API bearer key so the frontend stores it
/// in localStorage — user never has to copy it manually.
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
    // Start the embedded API server first. It keeps running for the lifetime
    // of the process regardless of window visibility.
    if let Err(e) = start_api_server() {
        eprintln!("brainiak-desktop: API startup warning: {e}");
    }

    // Block until the API socket accepts connections so the WebView never
    // hits "Failed to fetch" on first load.
    wait_for_api_ready();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            // ── System tray ───────────────────────────────────────────────────
            let show_item = MenuItem::with_id(app, "show", "Show Dashboard", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Brainiak", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

            let icon = app.default_window_icon()
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("no default window icon"))?;

            TrayIconBuilder::new()
                .icon(icon)
                .menu(&menu)
                .tooltip("Brainiak — click to show/hide")
                // Left-click toggles the window
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        let app = tray.app_handle();
                        if let Some(win) = app.get_webview_window("main") {
                            if win.is_visible().unwrap_or(false) {
                                win.hide().ok();
                            } else {
                                win.show().ok();
                                win.set_focus().ok();
                            }
                        }
                    }
                })
                // Menu item actions
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(win) = app.get_webview_window("main") {
                            win.show().ok();
                            win.set_focus().ok();
                        }
                    }
                    "quit" => {
                        // Graceful exit — kills the API server thread too.
                        app.exit(0);
                    }
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        // Close button hides to tray instead of quitting.
        .on_window_event(|win, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                win.hide().ok();
            }
        })
        .invoke_handler(tauri::generate_handler![get_api_key])
        .run(tauri::generate_context!())
        .expect("error while running brainiak desktop");
}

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
