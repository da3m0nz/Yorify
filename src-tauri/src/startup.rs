//! Opening Yorify at login, optionally hidden in the menu bar / tray.

use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

/// The argument the login item passes, so a start at login can stay in the tray.
const ARG: &str = "--autostart";

pub fn plugin<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec![ARG]))
}

/// Yorify was opened by the login item.
pub fn started_at_login() -> bool {
    std::env::args().any(|a| a == ARG)
}

/// Shows the main window, unless Yorify was opened at login, "start in the tray"
/// is on and there is a tray icon to bring it back with.
pub fn show_window(app: &AppHandle, start_in_tray: bool, has_tray: bool) {
    if started_at_login() && start_in_tray && has_tray {
        log::info!("opened at login: staying in the tray");
        return;
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
    }
}

#[tauri::command]
pub fn autostart_enabled(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, on: bool) -> Result<(), String> {
    let l = app.autolaunch();
    if on { l.enable() } else { l.disable() }.map_err(|e| e.to_string())
}
