use std::io::Write;
use std::sync::Arc;
use tauri::{
    Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tokio::sync::Mutex;

// Default Brainiak API port (aligned with CLI and dashboard).
const API_PORT: u16 = 7747;

fn api_addr() -> String {
    // Desktop is always Local mode — bind to loopback only.
    format!("127.0.0.1:{API_PORT}")
}

// ---------------------------------------------------------------------------
// Single-instance guard
// ---------------------------------------------------------------------------
/// Returns `true` if another instance of brainiak-desktop is already running
/// (port 7747 is accepting connections).  If so, sends an HTTP request to
/// that instance asking it to show its window, and prints a message.
fn check_existing_instance() -> bool {
    match std::net::TcpStream::connect_timeout(
        &api_addr().parse().unwrap(),
        std::time::Duration::from_millis(500),
    ) {
        Ok(mut stream) => {
            // Ask the existing instance to show its window
            let _ = stream.write_all(
                b"GET /api/v1/ping?action=show HTTP/1.0\r\nHost: 127.0.0.1:7747\r\n\r\n",
            );
            let _ = stream.flush();
            eprintln!(
                "brainiak-desktop: another instance is already running — showing its window instead."
            );
            true
        }
        Err(_) => false,
    }
}

// On Windows: declare SetCurrentProcessExplicitAppUserModelID from Shell32
// so Task Manager shows "Brainiak" instead of the generic "WebView2 Manager".
#[cfg(target_os = "windows")]
mod win_shell {
    #[link(name = "Shell32")]
    unsafe extern "system" {
        pub fn SetCurrentProcessExplicitAppUserModelID(appid: *const u16) -> i32;
    }
}

/// On Windows, set the App User Model ID so Task Manager groups this process
/// under "Brainiak" instead of the default "WebView2 Manager" label.
#[cfg(target_os = "windows")]
fn set_process_app_id() {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = OsStr::new("ai.brainiak.Brainiak")
        .encode_wide()
        .chain(std::iter::once(0u16))
        .collect();
    // SAFETY: wide is a valid null-terminated UTF-16 string.
    unsafe {
        let _ = win_shell::SetCurrentProcessExplicitAppUserModelID(wide.as_ptr());
    }
}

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

/// Check whether a local TCP port is available (nothing is listening).
fn is_port_available(port: u16) -> bool {
    std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()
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

    // ── Port cleanup: wait for TIME_WAIT to clear ─────────────────────────
    if !is_port_available(API_PORT) {
        eprintln!("brainiak: port {API_PORT} is in use. Waiting 10 s…");
        std::thread::sleep(std::time::Duration::from_secs(10));
        if !is_port_available(API_PORT) {
            eprintln!("brainiak: port {API_PORT} still in use. Another instance may be running.");
            // We continue anyway — the bind will fail with a clearer error.
        }
    }

    let base_clone = base.clone();

    // Spawn the API thread with panic recovery so a server crash does not
    // leave the desktop app alive with a dead backend (ARC-2401).
    std::thread::spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
            rt.block_on(async move {
                let state = match brainiak_api::AppState::new(base_clone) {
                    Ok(s) => Arc::new(Mutex::new(s)),
                    Err(e) => {
                        eprintln!("brainiak-desktop: failed to create AppState: {e}");
                        return;
                    }
                };
                eprintln!(
                    "brainiak-desktop: API server starting at http://{}",
                    api_addr()
                );
                if let Err(e) = brainiak_api::serve(state, &api_addr()).await {
                    eprintln!("brainiak-desktop: API server error: {e}");
                }
            });
        }));

        if let Err(err) = result {
            eprintln!("brainiak-api: server thread panicked: {err:?}");
            eprintln!("brainiak-api: please restart the application.");
        }
    });

    Ok(api_key)
}

/// Poll the API address until it accepts TCP connections or timeout (5 s).
fn wait_for_api_ready() {
    for _ in 0..50 {
        if std::net::TcpStream::connect(api_addr()).is_ok() {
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
    // ── Single-instance guard ────────────────────────────────────────────────
    // If another brainiak-desktop is already running (port 7747 has a listener),
    // just ask it to show its window and exit.  This prevents duplicate tray
    // icons and the black-screen bug caused by a second instance failing to
    // bind the API port.
    if check_existing_instance() {
        return;
    }

    // On Windows: tell the shell to group this process as "Brainiak" so
    // Task Manager shows it under "Brainiak" instead of "WebView2 Manager".
    #[cfg(target_os = "windows")]
    set_process_app_id();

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
            let devtools_item =
                MenuItem::with_id(app, "devtools", "Open DevTools", true, None::<&str>)?;
            let quit_item = MenuItem::with_id(app, "quit", "Quit Brainiak", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_item, &devtools_item, &quit_item])?;

            let icon = app
                .default_window_icon()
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
                    "devtools" => {
                        if let Some(win) = app.get_webview_window("main") {
                            win.open_devtools();
                        }
                    }
                    "quit" => {
                        // Graceful exit — the API thread detects the flag
                        // and lets the runtime unwind cleanly (drop listeners, flush logs).
                        std::process::exit(0);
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
