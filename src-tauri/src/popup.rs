//! A small window in the corner of the screen that shows each new song for a
//! few seconds while Yorify is in the background. It never takes the focus;
//! clicking it brings Yorify forward.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, LogicalPosition, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::player::PlayerState;
use crate::AppState;

const LABEL: &str = "popup";
const W: f64 = 340.0;
const H: f64 = 84.0;
/// Space between the popup and the edge of the screen (and the menu bar or taskbar).
const MARGIN: f64 = 16.0;
const SHOW_FOR: Duration = Duration::from_millis(5200);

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
    let _ = app.clone().run_on_main_thread(move || show(&app));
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

fn show(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else { return };
    if !crate::commands::app_settings(&state.db).popup || !in_background(app) {
        return;
    }
    let w = match app.get_webview_window(LABEL) {
        Some(w) => w,
        None => match WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("index.html#popup".into()))
            .title("Yorify")
            .inner_size(W, H)
            .resizable(false)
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
    if let Ok(Some(m)) = w.primary_monitor() {
        let scale = m.scale_factor();
        let area = m.work_area();
        let (x, y) = (area.position.x as f64 / scale, area.position.y as f64 / scale);
        let (aw, ah) = (area.size.width as f64 / scale, area.size.height as f64 / scale);
        // Top right on macOS, where notifications appear; bottom right elsewhere.
        let top = if cfg!(target_os = "macos") { y + MARGIN } else { y + ah - H - MARGIN };
        let _ = w.set_position(LogicalPosition::new(x + aw - W - MARGIN, top));
    }
    let _ = w.show();
    let n = SHOWN.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SHOW_FOR);
        if SHOWN.load(Ordering::SeqCst) == n {
            hide(&app);
        }
    });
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
