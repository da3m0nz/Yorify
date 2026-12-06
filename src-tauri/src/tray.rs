//! Menu bar (macOS) / system tray (Windows, Linux) icon, the mini player window
//! and system-wide keyboard shortcuts.

use crate::player::Cmd;
use crate::AppState;
use parking_lot::Mutex;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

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

const MINI_W: f64 = 400.0;
const MINI_H: f64 = 104.0;
const MINI_POS: &str = "miniPosition";

fn toggle_mini_now(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.close();
        return;
    }
    let built = WebviewWindowBuilder::new(app, "mini", WebviewUrl::App("index.html#mini".into()))
        .title("Yorify")
        .inner_size(MINI_W, MINI_H)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .background_color(tauri::window::Color(20, 20, 15, 255))
        .build();
    let w = match built {
        Ok(w) => w,
        Err(e) => {
            log::warn!("mini player: {e}");
            return;
        }
    };
    if let Some(p) = mini_position(app, &w) {
        let _ = w.set_position(p);
    }
    let _ = w.show();
    // Remember where it was dragged, for the next time it opens.
    let handle = app.clone();
    w.on_window_event(move |e| {
        if let tauri::WindowEvent::Moved(p) = e {
            let _ = handle
                .state::<AppState>()
                .db
                .set_setting(MINI_POS, &format!("{},{}", p.x, p.y));
        }
    });
}

/// The saved position if it is still on a screen, or else the bottom-right
/// corner of the main screen's work area (above the taskbar or Dock).
fn mini_position(app: &AppHandle, w: &tauri::WebviewWindow) -> Option<tauri::PhysicalPosition<i32>> {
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
        // At least the top-left corner must be on some screen.
        let visible = monitors.iter().any(|m| {
            let a = m.work_area();
            p.x >= a.position.x
                && p.y >= a.position.y
                && p.x < a.position.x + a.size.width as i32 - 40
                && p.y < a.position.y + a.size.height as i32 - 40
        });
        if visible {
            return Some(p);
        }
    }
    let m = w.primary_monitor().ok().flatten().or_else(|| monitors.into_iter().next())?;
    let a = m.work_area();
    let scale = m.scale_factor();
    let (mw, mh) = ((MINI_W * scale) as i32, (MINI_H * scale) as i32);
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

/// System-wide shortcuts (⌘⌥ on macOS, Ctrl+Alt elsewhere), the same keys as YoRHa FM:
/// P play/pause, → next, ← previous, Y show Yorify, M mini player.
pub fn shortcuts_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            match shortcut.key {
                Code::KeyP => send(app, Cmd::Toggle),
                Code::ArrowRight => send(app, Cmd::Next),
                Code::ArrowLeft => send(app, Cmd::Prev),
                Code::KeyY => show_main(app),
                Code::KeyM => toggle_mini(app),
                _ => {}
            }
        })
        .build()
}

pub fn register_shortcuts(app: &AppHandle, on: bool) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if !on {
        return;
    }
    let mods = if cfg!(target_os = "macos") {
        Modifiers::SUPER | Modifiers::ALT
    } else {
        Modifiers::CONTROL | Modifiers::ALT
    };
    for code in [
        Code::KeyP,
        Code::ArrowRight,
        Code::ArrowLeft,
        Code::KeyY,
        Code::KeyM,
    ] {
        // Another app may already use a combination; the others still work.
        if let Err(e) = gs.register(Shortcut::new(Some(mods), code)) {
            log::warn!("global shortcut {code:?}: {e}");
        }
    }
}
