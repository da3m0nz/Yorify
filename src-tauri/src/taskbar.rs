//! Previous, play/pause and next buttons in the window's taskbar preview on
//! Windows (the thumbnail toolbar). Other systems have no such place; this
//! module does nothing there.

#[cfg(target_os = "windows")]
mod imp {
    use crate::player::Cmd;
    use crate::AppState;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::OnceLock;
    use tauri::{AppHandle, Manager};
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        DefSubclassProc, ITaskbarList3, SetWindowSubclass, TaskbarList, THBF_ENABLED, THBN_CLICKED, THB_FLAGS, THB_ICON,
        THB_TOOLTIP, THUMBBUTTON,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconIndirect, RegisterWindowMessageW, HICON, ICONINFO, WM_COMMAND,
    };

    const PREV: u32 = 1;
    const TOGGLE: u32 = 2;
    const NEXT: u32 = 3;

    static APP: OnceLock<AppHandle> = OnceLock::new();
    static HWND_RAW: AtomicIsize = AtomicIsize::new(0);
    static ADDED: AtomicBool = AtomicBool::new(false);
    static PLAYING: AtomicBool = AtomicBool::new(false);
    static CREATED_MSG: OnceLock<u32> = OnceLock::new();

    /// The glyphs, as shapes in a 16 × 16 box: triangles and rectangles.
    enum Shape {
        Tri([(f32, f32); 3]),
        Rect(f32, f32, f32, f32),
    }

    fn glyph(id: u32, playing: bool) -> Vec<Shape> {
        use Shape::*;
        match (id, playing) {
            (PREV, _) => vec![Rect(3.0, 3.5, 5.0, 12.5), Tri([(13.0, 3.5), (13.0, 12.5), (5.5, 8.0)])],
            (NEXT, _) => vec![Tri([(3.0, 3.5), (3.0, 12.5), (10.5, 8.0)]), Rect(11.0, 3.5, 13.0, 12.5)],
            (_, true) => vec![Rect(4.0, 3.0, 7.0, 13.0), Rect(9.0, 3.0, 12.0, 13.0)],
            _ => vec![Tri([(4.5, 2.5), (4.5, 13.5), (13.0, 8.0)])],
        }
    }

    fn inside(s: &Shape, x: f32, y: f32) -> bool {
        match s {
            Shape::Rect(a, b, c, d) => x >= *a && x <= *c && y >= *b && y <= *d,
            Shape::Tri(p) => {
                let side = |(ax, ay): (f32, f32), (bx, by): (f32, f32)| (bx - ax) * (y - ay) - (by - ay) * (x - ax);
                let (d1, d2, d3) = (side(p[0], p[1]), side(p[1], p[2]), side(p[2], p[0]));
                !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
            }
        }
    }

    /// A white glyph on a clear background, smoothed with 4 × 4 samples per pixel.
    unsafe fn icon(id: u32, playing: bool, size: i32) -> Option<HICON> {
        let shapes = glyph(id, playing);
        let scale = 16.0 / size as f32;
        let mut bgra = vec![0u8; (size * size * 4) as usize];
        for py in 0..size {
            for px in 0..size {
                let mut hits = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let x = (px as f32 + (sx as f32 + 0.5) / 4.0) * scale;
                        let y = (py as f32 + (sy as f32 + 0.5) / 4.0) * scale;
                        if shapes.iter().any(|s| inside(s, x, y)) {
                            hits += 1;
                        }
                    }
                }
                let a = (hits * 255 / 16) as u8;
                let i = ((py * size + px) * 4) as usize;
                // Premultiplied white.
                bgra[i..i + 4].copy_from_slice(&[a, a, a, a]);
            }
        }
        let color = CreateBitmap(size, size, 1, 32, Some(bgra.as_ptr() as *const _));
        let mask_bits = vec![0u8; (((size + 15) / 16 * 2) * size) as usize];
        let mask = CreateBitmap(size, size, 1, 1, Some(mask_bits.as_ptr() as *const _));
        let info = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let out = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        out
    }

    fn tip(text: &str) -> [u16; 260] {
        let mut out = [0u16; 260];
        for (i, c) in text.encode_utf16().take(259).enumerate() {
            out[i] = c;
        }
        out
    }

    unsafe fn button(id: u32, playing: bool, size: i32) -> THUMBBUTTON {
        let label = match (id, playing) {
            (PREV, _) => "Previous",
            (NEXT, _) => "Next",
            (_, true) => "Pause",
            _ => "Play",
        };
        THUMBBUTTON {
            dwMask: THB_ICON | THB_TOOLTIP | THB_FLAGS,
            iId: id,
            iBitmap: 0,
            hIcon: icon(id, playing, size).unwrap_or_default(),
            szTip: tip(label),
            dwFlags: THBF_ENABLED,
        }
    }

    unsafe fn taskbar() -> Option<ITaskbarList3> {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let list: ITaskbarList3 = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).ok()?;
        list.HrInit().ok()?;
        Some(list)
    }

    fn hwnd() -> Option<HWND> {
        let raw = HWND_RAW.load(Ordering::SeqCst);
        (raw != 0).then(|| HWND(raw as *mut _))
    }

    fn icon_size(hwnd: HWND) -> i32 {
        let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
        (16 * dpi.max(96) as i32 / 96).max(16)
    }

    unsafe fn add_buttons() {
        let Some(h) = hwnd() else { return };
        let Some(list) = taskbar() else { return };
        let size = icon_size(h);
        let playing = PLAYING.load(Ordering::SeqCst);
        let buttons = [button(PREV, playing, size), button(TOGGLE, playing, size), button(NEXT, playing, size)];
        // Adding twice fails; after Explorer restarts the buttons must be added again.
        let r = if ADDED.load(Ordering::SeqCst) {
            list.ThumbBarUpdateButtons(h, &buttons)
        } else {
            list.ThumbBarAddButtons(h, &buttons)
        };
        if r.is_err() {
            let _ = list.ThumbBarAddButtons(h, &buttons);
        }
        ADDED.store(true, Ordering::SeqCst);
    }

    unsafe extern "system" fn subclass(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        _data: usize,
    ) -> LRESULT {
        if Some(&msg) == CREATED_MSG.get() {
            ADDED.store(false, Ordering::SeqCst);
            add_buttons();
        } else if msg == WM_COMMAND && ((wparam.0 >> 16) & 0xffff) as u32 == THBN_CLICKED {
            if let Some(app) = APP.get() {
                let cmd = match (wparam.0 & 0xffff) as u32 {
                    PREV => Some(Cmd::Prev),
                    TOGGLE => Some(Cmd::Toggle),
                    NEXT => Some(Cmd::Next),
                    _ => None,
                };
                if let Some(c) = cmd {
                    app.state::<AppState>().player.send(c);
                }
            }
            return LRESULT(0);
        }
        DefSubclassProc(hwnd, msg, wparam, lparam)
    }

    pub fn install(app: &AppHandle) {
        let Some(w) = app.get_webview_window("main") else { return };
        let Ok(h) = w.hwnd() else { return };
        let _ = APP.set(app.clone());
        HWND_RAW.store(h.0 as isize, Ordering::SeqCst);
        unsafe {
            let _ = CREATED_MSG.set(RegisterWindowMessageW(w!("TaskbarButtonCreated")));
            let hwnd = HWND(h.0 as *mut _);
            let _ = SetWindowSubclass(hwnd, Some(subclass), 0x59_6f, 0);
        }
    }

    pub fn set_playing(playing: bool) {
        if PLAYING.swap(playing, Ordering::SeqCst) == playing || !ADDED.load(Ordering::SeqCst) {
            return;
        }
        unsafe {
            let Some(h) = hwnd() else { return };
            let Some(list) = taskbar() else { return };
            let _ = list.ThumbBarUpdateButtons(h, &[button(TOGGLE, playing, icon_size(h))]);
        }
    }
}

#[cfg(target_os = "windows")]
pub use imp::{install, set_playing};

#[cfg(not(target_os = "windows"))]
pub fn install(_app: &tauri::AppHandle) {}

#[cfg(not(target_os = "windows"))]
pub fn set_playing(_playing: bool) {}
