//! The edge bar: a small handle at the bottom, left or right edge of the screen
//! (above the taskbar). Clicking it opens the player controls in place; they
//! hide again a few seconds after the pointer leaves or when you click
//! elsewhere. Set in Settings ("Edge bar"), off by default.

use tauri::{AppHandle, Emitter, LogicalPosition, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::AppState;

const LABEL: &str = "edge";
/// The handle: long side and thickness.
const HANDLE_LONG: f64 = 132.0;
/// WebKitGTK gets no clicks in a window only 10 pixels thick, so on Linux
/// the window is thicker; the extra part is see-through.
#[cfg(target_os = "linux")]
const HANDLE_THICK: f64 = 20.0;
#[cfg(not(target_os = "linux"))]
const HANDLE_THICK: f64 = 10.0;
/// The open bar at the bottom: most width and height.
const BAR_W: f64 = 1080.0;
const BAR_H: f64 = 96.0;
/// The open panel at the sides.
const SIDE_W: f64 = 300.0;
const SIDE_H: f64 = 460.0;
const GAP: f64 = 8.0;

fn mode(app: &AppHandle) -> String {
    app.try_state::<AppState>()
        .map(|s| crate::commands::app_settings(&s.db).edge_bar)
        .unwrap_or_default()
}

/// Makes, moves or removes the edge window to match the setting.
pub fn apply(app: &AppHandle) {
    let m = mode(app);
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !matches!(m.as_str(), "bottom" | "left" | "right") {
            if let Some(w) = a.get_webview_window(LABEL) {
                let _ = w.destroy();
            }
            return;
        }
        let w = match a.get_webview_window(LABEL) {
            Some(w) => w,
            None => match WebviewWindowBuilder::new(&a, LABEL, WebviewUrl::App("index.html#edge".into()))
                .title("Yorify")
                .inner_size(HANDLE_LONG, HANDLE_THICK)
                .min_inner_size(HANDLE_LONG, HANDLE_THICK)
                .max_inner_size(HANDLE_LONG, HANDLE_THICK)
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
                    log::warn!("edge bar: {e}");
                    return;
                }
            },
        };
        place(&w, &m, false);
        let _ = w.emit_to(LABEL, "edge-state", (m.as_str(), false));
        let _ = w.show();
    });
}

/// Sizes and places the window: the handle, or the open bar.
fn place(w: &tauri::WebviewWindow, mode: &str, open: bool) {
    let Ok(Some(mon)) = w.primary_monitor() else { return };
    let s = mon.scale_factor();
    let area = mon.work_area();
    let (x, y) = (area.position.x as f64 / s, area.position.y as f64 / s);
    let (aw, ah) = (area.size.width as f64 / s, area.size.height as f64 / s);
    let (ww, wh, px, py) = match (mode, open) {
        ("bottom", false) => (HANDLE_LONG, HANDLE_THICK, x + (aw - HANDLE_LONG) / 2.0, y + ah - HANDLE_THICK),
        ("bottom", true) => {
            let bw = BAR_W.min(aw - 2.0 * GAP);
            (bw, BAR_H, x + (aw - bw) / 2.0, y + ah - BAR_H - GAP)
        }
        (side, false) => {
            let px = if side == "left" { x } else { x + aw - HANDLE_THICK };
            (HANDLE_THICK, HANDLE_LONG, px, y + (ah - HANDLE_LONG) / 2.0)
        }
        (side, true) => {
            let h = SIDE_H.min(ah - 2.0 * GAP);
            let px = if side == "left" { x + GAP } else { x + aw - SIDE_W - GAP };
            (SIDE_W, h, px, y + (ah - h) / 2.0)
        }
    };
    // Held by an equal minimum and maximum, as the mini player is (GTK).
    crate::tray::resize(w, ww, wh);
    let _ = w.set_position(LogicalPosition::new(px, py));
}

/// Opens the controls (`open`) or folds them back into the handle.
#[tauri::command]
pub fn edge_open(app: AppHandle, open: bool) {
    let m = mode(&app);
    let a = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = a.get_webview_window(LABEL) {
            // The interface switches first when closing, so the controls never show squashed.
            let _ = w.emit_to(LABEL, "edge-state", (m.as_str(), open));
            place(&w, &m, open);
            if open {
                let _ = w.set_focus();
            }
        }
    });
}

/// The arrow over the cover: Yorify in full screen on Now Playing.
#[tauri::command]
pub fn edge_open_app(app: AppHandle) {
    edge_open(app.clone(), false);
    crate::tray::show_main(&app);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_fullscreen(true);
        let _ = w.emit_to("main", "open-now", true);
    }
}

/// The edge window asks for its mode when it loads.
#[tauri::command]
pub fn edge_mode(app: AppHandle) -> String {
    mode(&app)
}
