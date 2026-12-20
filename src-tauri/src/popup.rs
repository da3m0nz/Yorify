//! A small window in the corner of the screen that shows each new song for a
//! few seconds while Yorify is in the background. It never takes the focus;
//! clicking it brings Yorify forward. You can drag it anywhere (the place is
//! saved) and set its size, opacity and how long it stays in Settings.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, LogicalPosition, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::player::PlayerState;
use crate::AppState;

const LABEL: &str = "popup";
const W: f64 = 340.0;
const H: f64 = 84.0;
/// Space between the popup and the edge of the screen (and the menu bar or taskbar).
const MARGIN: f64 = 16.0;

static LAST: Mutex<Option<i64>> = Mutex::new(None);
/// Bumped on each popup, so an older timer doesn't hide a newer one.
static SHOWN: AtomicU64 = AtomicU64::new(0);

/// Called with every player update: shows the popup when a new song starts.
pub fn on_state(app: &AppHandle, st: &PlayerState) {
    let changed = {
        let mut last = LAST.lock().unwrap();
        let changed = st.track_id.is_some() && *last != st.track_id;
        *last = st.track_id;
        changed
    };
    if !changed || !st.playing {
        return;
    }
    let app = app.clone();
    let _ = app.clone().run_on_main_thread(move || show(&app, false));
}

fn in_background(app: &AppHandle) -> bool {
    let visible = |label: &str| {
        app.get_webview_window(label)
            .map(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
            .unwrap_or(false)
    };
    let main_focused = app
        .get_webview_window("main")
        .map(|w| w.is_focused().unwrap_or(false) && w.is_visible().unwrap_or(false))
        .unwrap_or(false);
    // The mini player already shows the song.
    !main_focused && !visible("mini")
}

/// Shows the popup; `preview` shows it even when it's off or Yorify is in front.
fn show(app: &AppHandle, preview: bool) {
    let Some(state) = app.try_state::<AppState>() else { return };
    let set = crate::commands::app_settings(&state.db);
    if !preview && (!set.popup || !in_background(app)) {
        return;
    }
    let zoom = set.popup_scale.clamp(0.8, 1.6);
    let (w_, h_) = (W * zoom, H * zoom);
    let w = match app.get_webview_window(LABEL) {
        Some(w) => w,
        None => match WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#popup".into()))
            .title("Yorify")
            .inner_size(w_, h_)
            .min_inner_size(w_, h_)
            .max_inner_size(w_, h_)
            .maximizable(false)
            .minimizable(false)
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .visible(false)
            .build()
        {
            Ok(w) => w,
            Err(e) => {
                log::warn!("popup: {e}");
                return;
            }
        },
    };
    crate::tray::resize(&w, w_, h_);
    let _ = w.set_zoom(zoom);
    place(&w, set.popup_pos, w_, h_);
    let _ = w.emit_to(LABEL, "popup-show", set.popup_opacity.clamp(0.3, 1.0));
    let _ = w.show();
    let n = SHOWN.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    let secs = set.popup_seconds.clamp(1, 10) as u64;
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(secs * 1000 + 200));
        if SHOWN.load(Ordering::SeqCst) == n {
            hide(&app);
        }
    });
}

/// Puts the popup where it was dragged, if that's still on a screen; otherwise
/// in the corner (top right on macOS, where notifications appear; bottom right elsewhere).
fn place(w: &tauri::WebviewWindow, pos: Option<(f64, f64)>, ww: f64, wh: f64) {
    if let Some((px, py)) = pos {
        let on_screen = w.available_monitors().unwrap_or_default().iter().any(|m| {
            let s = m.scale_factor();
            let (x, y) = (m.position().x as f64 / s, m.position().y as f64 / s);
            let (mw, mh) = (m.size().width as f64 / s, m.size().height as f64 / s);
            px + ww / 2.0 >= x && px + ww / 2.0 <= x + mw && py + wh / 2.0 >= y && py + wh / 2.0 <= y + mh
        });
        if on_screen {
            let _ = w.set_position(LogicalPosition::new(px, py));
            return;
        }
    }
    if let Ok(Some(m)) = w.primary_monitor() {
        let scale = m.scale_factor();
        let area = m.work_area();
        let (x, y) = (area.position.x as f64 / scale, area.position.y as f64 / scale);
        let (aw, ah) = (area.size.width as f64 / scale, area.size.height as f64 / scale);
        let top = if cfg!(target_os = "macos") { y + MARGIN } else { y + ah - wh - MARGIN };
        let _ = w.set_position(LogicalPosition::new(x + aw - ww - MARGIN, top));
    }
}

fn save_pos(app: &AppHandle, pos: Option<(f64, f64)>) {
    let Some(state) = app.try_state::<AppState>() else { return };
    let mut set = crate::commands::app_settings(&state.db);
    set.popup_pos = pos;
    if let Ok(v) = serde_json::to_string(&set) {
        let _ = state.db.set_setting("app", &v);
    }
}

fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.hide();
    }
}

/// Hides the popup (clicked, or the pointer is over it and it was closed).
#[tauri::command]
pub fn popup_hide(app: AppHandle) {
    hide(&app);
}

/// Keeps the popup up while the pointer is over it; it hides a moment after the pointer leaves.
#[tauri::command]
pub fn popup_hold(app: AppHandle, hold: bool) {
    let n = SHOWN.fetch_add(1, Ordering::SeqCst) + 1;
    if !hold {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1800));
            if SHOWN.load(Ordering::SeqCst) == n {
                hide(&app);
            }
        });
    }
}

/// Saves where the popup was dragged to (its logical top-left corner).
#[tauri::command]
pub fn popup_save_pos(app: AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        if let (Ok(p), Ok(f)) = (w.outer_position(), w.scale_factor()) {
            save_pos(&app, Some((p.x as f64 / f, p.y as f64 / f)));
        }
    }
}

/// Shows the popup now with the current settings (the Settings preview).
#[tauri::command]
pub fn popup_preview(app: AppHandle) {
    let a = app.clone();
    let _ = app.run_on_main_thread(move || show(&a, true));
}

/// Moves the popup back to its corner.
#[tauri::command]
pub fn popup_reset(app: AppHandle) {
    save_pos(&app, None);
    if let Some(w) = app.get_webview_window(LABEL) {
        if w.is_visible().unwrap_or(false) {
            let a = app.clone();
            let _ = app.run_on_main_thread(move || show(&a, true));
        }
    }
}
