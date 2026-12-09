//! Automatic updates. A few seconds after Yorify starts, and then every six hours,
//! it looks for a newer release (the same signed `latest.json` as Settings →
//! Updates) and downloads it in the background. The new version is installed
//! when Yorify quits, or right away with "Restart now". Settings can turn this off.

use parking_lot::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

struct Ready {
    update: Update,
    bytes: Vec<u8>,
}

static READY: Mutex<Option<Ready>> = Mutex::new(None);

const FIRST_CHECK: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(6 * 3600);

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::Builder::new()
        .name("updates".into())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK);
            loop {
                if let Err(err) = tauri::async_runtime::block_on(fetch(&app)) {
                    log::info!("update check: {err}");
                }
                std::thread::sleep(EVERY);
            }
        })
        .ok();
}

/// Downloads a newer version, if there is one and automatic updates are on.
async fn fetch(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<crate::AppState>();
    if !crate::commands::app_settings(&state.db).auto_update || READY.lock().is_some() {
        return Ok(());
    }
    let Some(update) = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())? else {
        return Ok(());
    };
    let bytes = update.download(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    let version = update.version.clone();
    log::info!("Yorify {version} is downloaded and installs when Yorify quits");
    *READY.lock() = Some(Ready { update, bytes });
    let _ = app.emit("update-ready", &version);
    Ok(())
}

/// The version that is downloaded and waiting to be installed.
#[tauri::command]
pub fn update_ready() -> Option<String> {
    READY.lock().as_ref().map(|r| r.update.version.clone())
}

/// Installs the downloaded version and starts it.
#[tauri::command]
pub fn install_update_now(app: AppHandle) -> Result<(), String> {
    let Some(ready) = READY.lock().take() else {
        return Err("No update is waiting.".into());
    };
    app.state::<crate::AppState>().player.send(crate::player::Cmd::Save);
    // On Windows the installer takes over here: Yorify closes, and the installer
    // starts the new version when it's done.
    if let Err(err) = ready.update.install(&ready.bytes) {
        let msg = err.to_string();
        *READY.lock() = Some(ready);
        return Err(msg);
    }
    app.restart();
}

/// Called as Yorify quits: installs a downloaded version without starting it,
/// so the next start opens the new version.
pub fn install_on_exit() {
    let Some(ready) = READY.lock().take() else { return };
    let update = ready.update.restart_after_install(false);
    if let Err(err) = update.install(&ready.bytes) {
        log::warn!("couldn't install the update: {err}");
    }
}
