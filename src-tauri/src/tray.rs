//! Menu bar (macOS) / system tray (Windows, Linux) icon, the mini player window
//! and system-wide keyboard shortcuts.

use crate::player::Cmd;
use crate::AppState;
use parking_lot::Mutex;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const TRAY_ID: &str = "yorify";

pub struct TrayItems {
    show: MenuItem<tauri::Wry>,
    toggle: MenuItem<tauri::Wry>,
    next: MenuItem<tauri::Wry>,
    prev: MenuItem<tauri::Wry>,
    mini: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

pub struct TrayState(pub Mutex<Option<TrayItems>>);

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn toggle_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
            let _ = w.hide();
        } else {
            show_main(app);
        }
    }
}

/// Opens or closes the mini player, a small always-on-top window.
///
/// The window is built on its own thread. On Windows, building a webview while
/// the main thread is handling a menu click, a shortcut or a command blocks
/// forever: the window stays black and the whole app stops responding.
pub fn toggle_mini(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || toggle_mini_now(&app));
}

/// The mini player's two sizes: the full player, and a slim bar.
const MINI_FULL: (f64, f64) = (340.0, 560.0);
const MINI_BAR: (f64, f64) = (420.0, 88.0);
const MINI_POS: &str = "miniPosition";
const MINI_MODE: &str = "miniMode";

fn mini_size(app: &AppHandle) -> (f64, f64) {
    match app.state::<AppState>().db.get_setting(MINI_MODE).as_deref() {
        Some("bar") => MINI_BAR,
        _ => MINI_FULL,
    }
}

/// Set while the mini player has minimized the main window.
static MINIMIZED_MAIN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn toggle_mini_now(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.close();
        return;
    }
    let (mw, mh) = mini_size(app);
    let built = WebviewWindowBuilder::new(app, "mini", WebviewUrl::App("index.html#mini".into()))
        .title("Yorify")
        .inner_size(mw, mh)
        .min_inner_size(mw, mh)
        .max_inner_size(mw, mh)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build();
    let w = match built {
        Ok(w) => w,
        Err(e) => {
            log::warn!("mini player: {e}");
            return;
        }
    };
    if let Some(p) = mini_position(app, &w, (mw, mh)) {
        let _ = w.set_position(p);
    }
    let _ = w.show();
    resize(&w, mw, mh);
    // Move Yorify out of the way while the mini player is open.
    if crate::commands::app_settings(&app.state::<AppState>().db).mini_hides_main {
        if let Some(main) = app.get_webview_window("main") {
            if main.is_visible().unwrap_or(false) && !main.is_minimized().unwrap_or(false) {
                let _ = main.minimize();
                MINIMIZED_MAIN.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }
    // Remember where it was dragged, for the next time it opens.
    let handle = app.clone();
    w.on_window_event(move |e| match e {
        tauri::WindowEvent::Moved(p) => {
            let _ = handle
                .state::<AppState>()
                .db
                .set_setting(MINI_POS, &format!("{},{}", p.x, p.y));
        }
        tauri::WindowEvent::Destroyed => {
            if MINIMIZED_MAIN.swap(false, std::sync::atomic::Ordering::SeqCst) {
                show_main(&handle);
            }
        }
        _ => {}
    });
}

/// Switches the mini player between the full player and the slim bar,
/// keeping it on screen (it grows upwards when it sits low).
#[tauri::command]
pub fn set_mini_mode(app: AppHandle, mode: String) {
    let _ = app.state::<AppState>().db.set_setting(MINI_MODE, &mode);
    let Some(w) = app.get_webview_window("mini") else { return };
    let (nw, nh) = mini_size(&app);
    let scale = w.scale_factor().unwrap_or(1.0);
    let old = w.outer_size().map(|s| s.height as f64 / scale).unwrap_or(nh);
    resize(&w, nw, nh);
    if let (Ok(pos), Ok(Some(m))) = (w.outer_position(), w.current_monitor()) {
        let area = m.work_area();
        let bottom = area.position.y + area.size.height as i32;
        let grow = ((nh - old) * scale) as i32;
        let mut y = pos.y;
        if pos.y + (nh * scale) as i32 > bottom {
            y = (pos.y - grow.max(0)).max(area.position.y);
        } else if grow < 0 && pos.y + (old * scale) as i32 >= bottom - 8 {
            // It was sitting on the bottom edge: keep it there.
            y = pos.y - grow;
        }
        // The bar is wider than the full player: keep it on the screen sideways too.
        let right = area.position.x + area.size.width as i32 - (nw * scale) as i32;
        let x = pos.x.min(right).max(area.position.x);
        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

#[tauri::command]
pub fn get_mini_mode(app: AppHandle) -> String {
    app.state::<AppState>().db.get_setting(MINI_MODE).unwrap_or_else(|| "full".into())
}

/// Closes the mini player and brings Yorify back.
#[tauri::command]
pub fn expand_mini(app: AppHandle) {
    MINIMIZED_MAIN.store(false, std::sync::atomic::Ordering::SeqCst);
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.close();
    }
    show_main(&app);
}

/// The saved position if it is still on a screen, or else the bottom-right
/// corner of the main screen's work area (above the taskbar or Dock).
/// Sets the mini player's size. Its size is held by an equal minimum and
/// maximum, not by "not resizable": GTK fixes a non-resizable window at the
/// size it has at that moment, before a new size has been applied.
pub(crate) fn resize(w: &tauri::WebviewWindow, width: f64, height: f64) {
    let size = tauri::LogicalSize::new(width, height);
    let _ = w.set_max_size(None::<tauri::LogicalSize<f64>>);
    let _ = w.set_min_size(None::<tauri::LogicalSize<f64>>);
    let _ = w.set_size(size);
    let _ = w.set_min_size(Some(size));
    let _ = w.set_max_size(Some(size));
    clip_clicks(w, width, height);
}

/// Linux may make the window taller than asked (GTK keeps a minimum height),
/// and the rest of it is see-through: let clicks there reach what is below.
#[cfg(target_os = "linux")]
fn clip_clicks(w: &tauri::WebviewWindow, width: f64, height: f64) {
    let win = w.clone();
    let _ = w.run_on_main_thread(move || {
        use gtk::prelude::*;
        let Ok(gw) = win.gtk_window() else { return };
        let Some(gdk) = gw.window() else { return };
        let rect = gtk::cairo::RectangleInt::new(0, 0, width.ceil() as i32, height.ceil() as i32);
        gdk.input_shape_combine_region(&gtk::cairo::Region::create_rectangle(&rect), 0, 0);
    });
}

#[cfg(not(target_os = "linux"))]
fn clip_clicks(_: &tauri::WebviewWindow, _: f64, _: f64) {}

fn mini_position(app: &AppHandle, w: &tauri::WebviewWindow, (width, height): (f64, f64)) -> Option<tauri::PhysicalPosition<i32>> {
    let saved = app
        .state::<AppState>()
        .db
        .get_setting(MINI_POS)
        .and_then(|v| {
            let (x, y) = v.split_once(',')?;
            Some(tauri::PhysicalPosition::new(x.trim().parse::<i32>().ok()?, y.trim().parse::<i32>().ok()?))
        });
    let monitors = w.available_monitors().unwrap_or_default();
    if let Some(p) = saved {
        // On the screen that holds its top-left corner, and moved back so all
        // of it shows (it may have grown from the bar to the full player).
        let screen = monitors.iter().find(|m| {
            let a = m.work_area();
            p.x >= a.position.x
                && p.y >= a.position.y
                && p.x < a.position.x + a.size.width as i32
                && p.y < a.position.y + a.size.height as i32
        });
        if let Some(m) = screen {
            let a = m.work_area();
            let scale = m.scale_factor();
            let (wd, h) = ((width * scale) as i32, (height * scale) as i32);
            let x = p.x.min(a.position.x + a.size.width as i32 - wd).max(a.position.x);
            let y = p.y.min(a.position.y + a.size.height as i32 - h).max(a.position.y);
            return Some(tauri::PhysicalPosition::new(x, y));
        }
    }
    let m = w.primary_monitor().ok().flatten().or_else(|| monitors.into_iter().next())?;
    let a = m.work_area();
    let scale = m.scale_factor();
    // Not from the window: before it is shown its size can read as zero.
    let (mw, mh) = ((width * scale) as i32, (height * scale) as i32);
    let margin = (24.0 * scale) as i32;
    Some(tauri::PhysicalPosition::new(
        a.position.x + a.size.width as i32 - mw - margin,
        a.position.y + a.size.height as i32 - mh - margin,
    ))
}

fn send(app: &AppHandle, cmd: Cmd) {
    app.state::<AppState>().player.send(cmd);
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show Yorify", true, None::<&str>)?;
    let toggle = MenuItem::with_id(app, "toggle", "Play", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "Next", true, None::<&str>)?;
    let prev = MenuItem::with_id(app, "prev", "Previous", true, None::<&str>)?;
    let mini = MenuItem::with_id(app, "mini", "Mini Player", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Yorify", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &show,
            &PredefinedMenuItem::separator(app)?,
            &toggle,
            &next,
            &prev,
            &PredefinedMenuItem::separator(app)?,
            &mini,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;

    // macOS: a monochrome template icon that follows the menu bar's colour.
    // Elsewhere: the coloured app icon.
    #[cfg(target_os = "macos")]
    let icon = Image::from_bytes(include_bytes!("../icons/tray-template.png"))?;
    #[cfg(not(target_os = "macos"))]
    let icon = Image::from_bytes(include_bytes!("../icons/tray-windows.png"))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .icon_as_template(cfg!(target_os = "macos"))
        .tooltip("Yorify")
        .menu(&menu)
        // macOS: clicking a menu bar item opens its menu. Windows: left click opens
        // the window, right click the menu.
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => show_main(app),
            "toggle" => send(app, Cmd::Toggle),
            "next" => send(app, Cmd::Next),
            "prev" => send(app, Cmd::Prev),
            "mini" => toggle_mini(app),
            "quit" => {
                send(app, Cmd::Save);
                app.exit(0)
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if !cfg!(target_os = "macos") {
                    toggle_main(tray.app_handle());
                }
            }
        })
        .build(app)?;
    app.manage(TrayState(Mutex::new(Some(TrayItems {
        show,
        toggle,
        next,
        prev,
        mini,
        quit,
    }))));
    Ok(())
}

#[derive(serde::Deserialize)]
pub struct TrayLabels {
    show: String,
    play: String,
    pause: String,
    next: String,
    prev: String,
    mini: String,
    quit: String,
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    }
}

/// Called by the interface when the song, play state or language changes.
#[tauri::command]
pub fn update_tray(app: AppHandle, text: String, playing: bool, labels: TrayLabels) {
    crate::taskbar::set_playing(playing);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let tip = if text.is_empty() {
            "Yorify".to_string()
        } else {
            truncate(&text, 120)
        };
        let _ = tray.set_tooltip(Some(tip));
    }
    if let Some(items) = app.state::<TrayState>().0.lock().as_ref() {
        let _ = items.show.set_text(&labels.show);
        let _ = items
            .toggle
            .set_text(if playing { &labels.pause } else { &labels.play });
        let _ = items.next.set_text(&labels.next);
        let _ = items.prev.set_text(&labels.prev);
        let _ = items.mini.set_text(&labels.mini);
        let _ = items.quit.set_text(&labels.quit);
    }
}

#[tauri::command]
pub async fn toggle_mini_player(app: AppHandle) {
    toggle_mini(&app);
}

#[tauri::command]
pub fn show_main_window(app: AppHandle) {
    show_main(&app);
}

/// Which action each registered system-wide shortcut runs (by shortcut id).
static KEYMAP: std::sync::Mutex<Vec<(u32, String)>> = std::sync::Mutex::new(Vec::new());

/// Runs an action from a system-wide shortcut. Playback goes straight to the
/// player; the rest (volume, favorite…) is done by the main window.
fn run_action(app: &AppHandle, action: &str) {
    match action {
        "playPause" => send(app, Cmd::Toggle),
        "next" => send(app, Cmd::Next),
        "prev" => send(app, Cmd::Prev),
        "seekForward" => send(app, Cmd::SeekBy(10_000)),
        "seekBack" => send(app, Cmd::SeekBy(-10_000)),
        "showApp" => show_main(app),
        "mini" => toggle_mini(app),
        other => {
            let _ = tauri::Emitter::emit_to(app, "main", "shortcut", other);
        }
    }
}

/// System-wide shortcuts. The defaults (⌘⌥ on macOS, Ctrl+Alt elsewhere) are the
/// same keys as YoRHa FM: P play/pause, → next, ← previous, Y show Yorify, M mini player.
pub fn shortcuts_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let action = KEYMAP
                .lock()
                .ok()
                .and_then(|m| m.iter().find(|(id, _)| *id == shortcut.id()).map(|(_, a)| a.clone()));
            if let Some(a) = action {
                run_action(app, &a);
            }
        })
        .build()
}

/// Registers the system-wide keys; returns the combinations another app already holds.
pub fn register_shortcuts(app: &AppHandle, on: bool, keys: &std::collections::BTreeMap<String, String>) -> Vec<String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut map = KEYMAP.lock().unwrap_or_else(|e| e.into_inner());
    map.clear();
    let mut failed = vec![];
    if !on {
        return failed;
    }
    for (action, combo) in keys {
        if combo.is_empty() {
            continue;
        }
        let Ok(sc) = combo.parse::<Shortcut>() else {
            log::warn!("global shortcut {combo}: not a key combination");
            continue;
        };
        // Another app may already use a combination; the others still work.
        match gs.register(sc) {
            Ok(()) => map.push((sc.id(), action.clone())),
            Err(e) => {
                log::warn!("global shortcut {combo}: {e}");
                failed.push(combo.clone());
            }
        }
    }
    failed
}

#[cfg(test)]
mod tests {
    use super::Shortcut;

    #[test]
    fn default_keys_parse() {
        let s = crate::commands::default_app_settings();
        for combo in s.global_keys.values().chain(s.app_keys.values()) {
            assert!(combo.parse::<Shortcut>().is_ok(), "{combo}");
        }
        for combo in ["Super+Alt+KeyP", "Ctrl+Shift+Digit1", "Alt+Space", "Ctrl+Alt+MediaPlayPause", "Shift+F5"] {
            assert!(combo.parse::<Shortcut>().is_ok(), "{combo}");
        }
    }
}
