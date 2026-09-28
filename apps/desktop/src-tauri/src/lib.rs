pub mod composition;

use std::sync::Arc;
use tauri::{
    Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

// Default Brainiak API port (aligned with CLI and dashboard).
const API_PORT: u16 = 7747;

fn api_addr() -> String {
    // Desktop is always Local mode — bind to loopback only.
    format!("127.0.0.1:{API_PORT}")
}

// ---------------------------------------------------------------------------
// Single-instance guard
// ---------------------------------------------------------------------------

/// Check whether a process with the given PID is currently alive.
///
/// On Windows: uses `tasklist /FI "PID eq <pid>"`.
/// On non-Windows: uses `kill -0 <pid>` (standard POSIX check).
fn is_pid_alive(pid: u32) -> bool {
    #[cfg(target_os = "windows")]
    {
        let output = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/NH"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .output();
        match output {
            Ok(out) => {
                let stdout = String::from_utf8_lossy(&out.stdout);
                // tasklist prints "INFO: No tasks are running ..." when nothing matches.
                stdout.contains(&pid.to_string())
            }
            Err(_) => false,
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        // kill -0 does not send a signal, just checks if the PID exists.
        let output = std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        matches!(output, Ok(status) if status.success())
    }
}

/// Returns `Ok(())` if this is the only instance, or `Err(msg)` if another
/// instance is already running.  Uses a PID-based lock file in the system
/// temp directory so it never conflicts with the CLI API server on port 7747.
///
/// **Stale-lock recovery:** The lock file stores the PID of the process that
/// created it.  If the lock file exists but that PID is no longer alive
/// (e.g. after a crash or `taskkill /F`), the stale lock is removed
/// automatically and this instance proceeds to start normally.
fn ensure_single_instance() -> Result<(), String> {
    let lock_file = std::env::temp_dir().join("brainiak-desktop.lock");
    let our_pid = std::process::id();

    // Try to create the file exclusively (create_new fails if it exists).
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_file)
    {
        Ok(mut file) => {
            // We got the lock — write our PID into it for stale detection.
            use std::io::Write;
            let _ = write!(file, "{our_pid}");
            Ok(())
        }
        Err(_) => {
            // Lock file exists — read the PID and check if it's still alive.
            let existing_pid = std::fs::read_to_string(&lock_file)
                .ok()
                .and_then(|s| s.trim().parse::<u32>().ok());

            match existing_pid {
                Some(pid) if pid != our_pid && is_pid_alive(pid) => {
                    // The PID in the lock file belongs to a running process —
                    // a real other instance is active.
                    Err("Another instance is already running".to_string())
                }
                _ => {
                    // Either:
                    //   - the PID file is empty/corrupt (old-style lock), or
                    //   - the PID is our own (shouldn't happen, but safe), or
                    //   - the PID is dead (stale lock from crash/force-kill).
                    //
                    // In all cases, remove the stale lock and re-create it.
                    let _ = std::fs::remove_file(&lock_file);
                    match std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&lock_file)
                    {
                        Ok(mut file) => {
                            use std::io::Write;
                            let _ = write!(file, "{our_pid}");
                            eprintln!(
                                "brainiak-desktop: removed stale lock file (PID {our_pid} now owns it)"
                            );
                            Ok(())
                        }
                        Err(e) => Err(format!(
                            "Could not create lock file after removing stale lock: {e}"
                        )),
                    }
                }
            }
        }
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
    let api_key = brainiak_api::load_or_create_api_key(&storage, &base)?;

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
                    Ok(s) => Arc::new(s),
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
        .and_then(|s| brainiak_api::load_or_create_api_key(&s, &base).ok())
        .unwrap_or_default()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // ── Single-instance guard ────────────────────────────────────────────────
    // If another brainiak-desktop is already running (lock file exists in temp
    // AND the process is alive), print a message and exit.  If the lock file
    // exists but no process is running (stale lock from a crash or force-kill),
    // it is removed automatically and this instance proceeds normally.
    if let Err(msg) = ensure_single_instance() {
        eprintln!("brainiak-desktop: {msg}");
        return;
    }

    // Register a panic hook to clean up the lock file on panic, so an
    // unexpected crash doesn't leave a stale lock for the next launch.
    let panic_lock = std::env::temp_dir().join("brainiak-desktop.lock");
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = std::fs::remove_file(&panic_lock);
        default_hook(info);
    }));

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

    let mut builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());
    // The MCP bridge is development-only and loopback-bound by default.
    // It exposes the WebView on port 9223 for UI review automation.
    #[cfg(debug_assertions)]
    {
        builder = builder.plugin(
            tauri_plugin_mcp_bridge::Builder::new()
                .bind_address("127.0.0.1")
                .base_port(9223)
                .build(),
        );
    }

    builder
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
                        // Clean up the single-instance lock file before exiting
                        // so the next launch doesn't hit a stale lock.
                        let lock_file = std::env::temp_dir().join("brainiak-desktop.lock");
                        let _ = std::fs::remove_file(&lock_file);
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
