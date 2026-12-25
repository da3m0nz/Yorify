//! System media controls: keyboard and headphone media keys, plus the
//! operating system's "now playing" display.
//!
//! * macOS: Now Playing in Control Center and the menu bar (MPRemoteCommandCenter).
//! * Windows: the media overlay and lock screen (System Media Transport Controls).
//! * Linux: MPRIS, used by GNOME, KDE and `playerctl`.
//!
//! Audio is played by the Rust engine, not the web view, so the web view's own
//! Media Session can't do this; the app talks to the OS directly through souvlaki.
//! Everything runs on the main thread, which these platform APIs expect.

use crate::db::Db;
use crate::player::{Cmd, PlayerState};
use parking_lot::Mutex;
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
    SeekDirection,
};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// A plugin (YoRHa FM) is the one playing: media keys go to it, and Now Playing shows it.
static LIVE: AtomicBool = AtomicBool::new(false);

/// What a plugin is playing, for Now Playing.
#[derive(serde::Deserialize, Clone, Debug)]
pub struct LiveInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art: Option<String>,
    pub playing: bool,
}

thread_local! {
    static CONTROLS: RefCell<Option<MediaControls>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct Last {
    track: Option<i64>,
    playing: bool,
    position_ms: u64,
    at: Option<Instant>,
}

pub struct MediaSession {
    app: AppHandle,
    db: Arc<Db>,
    covers: PathBuf,
    last: Mutex<Last>,
}

fn handle(app: &AppHandle, tx: &Sender<Cmd>, event: MediaControlEvent) {
    if LIVE.load(Ordering::Relaxed) {
        let action = match event {
            MediaControlEvent::Play => "play",
            MediaControlEvent::Pause | MediaControlEvent::Stop => "pause",
            MediaControlEvent::Toggle => "toggle",
            MediaControlEvent::Next => "next",
            MediaControlEvent::Previous => "prev",
            _ => "",
        };
        if !action.is_empty() {
            use tauri::Emitter;
            let _ = app.emit("plugin-media", action);
            return;
        }
    }
    let cmd = match event {
        MediaControlEvent::Play => Cmd::Play,
        MediaControlEvent::Pause | MediaControlEvent::Stop => Cmd::Pause,
        MediaControlEvent::Toggle => Cmd::Toggle,
        MediaControlEvent::Next => Cmd::Next,
        MediaControlEvent::Previous => Cmd::Prev,
        MediaControlEvent::Seek(d) => Cmd::SeekBy(if d == SeekDirection::Forward {
            10_000
        } else {
            -10_000
        }),
        MediaControlEvent::SeekBy(d, by) => {
            let ms = by.as_millis() as i64;
            Cmd::SeekBy(if d == SeekDirection::Forward { ms } else { -ms })
        }
        MediaControlEvent::SetPosition(MediaPosition(p)) => Cmd::Seek(p.as_millis() as u64),
        MediaControlEvent::SetVolume(v) => Cmd::Volume(v as f32),
        MediaControlEvent::SetShuffle(on) => Cmd::Shuffle(on),
        MediaControlEvent::Raise => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
            return;
        }
        MediaControlEvent::Quit => {
            app.exit(0);
            return;
        }
        _ => return,
    };
    let _ = tx.send(cmd);
}

impl MediaSession {
    pub fn start(
        app: &AppHandle,
        db: Arc<Db>,
        covers: PathBuf,
        tx: Sender<Cmd>,
    ) -> Arc<MediaSession> {
        // Windows needs the window handle; raw pointers aren't Send, so pass it as a number.
        #[cfg(target_os = "windows")]
        let hwnd: Option<usize> = app
            .get_webview_window("main")
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as usize);
        #[cfg(not(target_os = "windows"))]
        let hwnd: Option<usize> = None;

        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            let config = PlatformConfig {
                display_name: "Yorify",
                dbus_name: "yorify",
                hwnd: hwnd.map(|h| h as *mut std::ffi::c_void),
            };
            match MediaControls::new(config) {
                Ok(mut c) => {
                    let app = handle.clone();
                    if let Err(e) = c.attach(move |ev| handle_event(&app, &tx, ev)) {
                        log::warn!("media controls unavailable: {e:?}");
                        return;
                    }
                    CONTROLS.with(|s| *s.borrow_mut() = Some(c));
                }
                Err(e) => log::warn!("media controls unavailable: {e:?}"),
            }
        });
        Arc::new(MediaSession {
            app: app.clone(),
            db,
            covers,
            last: Mutex::new(Last::default()),
        })
    }

    /// A plugin started or stopped being the one playing.
    pub fn set_live(&self, info: Option<LiveInfo>) {
        LIVE.store(info.is_some(), Ordering::Relaxed);
        // When the plugin lets go, the next player update shows the song again.
        *self.last.lock() = Last {
            track: Some(-1),
            ..Last::default()
        };
        let Some(info) = info else { return };
        let _ = self.app.run_on_main_thread(move || {
            CONTROLS.with(|c| {
                let mut c = c.borrow_mut();
                let Some(c) = c.as_mut() else { return };
                let _ = c.set_metadata(MediaMetadata {
                    title: Some(&info.title),
                    artist: Some(&info.artist),
                    album: Some(&info.album),
                    cover_url: info.art.as_deref(),
                    duration: None,
                });
                let _ = c.set_playback(if info.playing {
                    MediaPlayback::Playing { progress: None }
                } else {
                    MediaPlayback::Paused { progress: None }
                });
            });
        });
    }

    /// Called with every player update; only talks to the OS when something it shows changed.
    pub fn update(&self, s: &PlayerState) {
        if LIVE.load(Ordering::Relaxed) {
            return;
        }
        let mut last = self.last.lock();
        let track_changed = last.track != s.track_id;
        // A seek: the position moved more than expected since the last update.
        let expected = match (last.at, last.playing) {
            (Some(at), true) => last.position_ms + at.elapsed().as_millis() as u64,
            _ => last.position_ms,
        };
        let jumped = s.position_ms.abs_diff(expected) > 1500;
        if !track_changed && last.playing == s.playing && !jumped {
            last.position_ms = s.position_ms;
            last.at = Some(Instant::now());
            return;
        }
        *last = Last {
            track: s.track_id,
            playing: s.playing,
            position_ms: s.position_ms,
            at: Some(Instant::now()),
        };
        drop(last);

        let meta = if track_changed {
            match s
                .track_id
                .and_then(|id| self.db.tracks_by_ids(&[id]).ok())
                .and_then(|v| v.into_iter().next())
            {
                Some(t) => {
                    let cover = crate::scanner::cover_path(&self.covers, t.album_id);
                    let cover = (t.has_cover && cover.exists())
                        .then(|| format!("file://{}", cover.display()));
                    Some(Some((
                        t.title,
                        t.artist,
                        t.album,
                        cover,
                        t.duration_ms as u64,
                    )))
                }
                None => Some(None),
            }
        } else {
            None
        };
        let progress = Some(MediaPosition(Duration::from_millis(s.position_ms)));
        let playback = match (s.track_id, s.playing) {
            (None, _) => MediaPlayback::Stopped,
            (Some(_), true) => MediaPlayback::Playing { progress },
            (Some(_), false) => MediaPlayback::Paused { progress },
        };
        let _ = self.app.run_on_main_thread(move || {
            CONTROLS.with(|c| {
                let mut c = c.borrow_mut();
                let Some(c) = c.as_mut() else { return };
                if let Some(meta) = meta {
                    let r = match &meta {
                        Some((title, artist, album, cover, dur)) => c.set_metadata(MediaMetadata {
                            title: Some(title),
                            artist: Some(artist),
                            album: Some(album),
                            cover_url: cover.as_deref(),
                            duration: Some(Duration::from_millis(*dur)),
                        }),
                        None => c.set_metadata(MediaMetadata::default()),
                    };
                    if let Err(e) = r {
                        log::warn!("media metadata: {e:?}");
                    }
                }
                if let Err(e) = c.set_playback(playback) {
                    log::warn!("media playback state: {e:?}");
                }
            });
        });
    }
}

fn handle_event(app: &AppHandle, tx: &Sender<Cmd>, ev: MediaControlEvent) {
    handle(app, tx, ev)
}
