//! Watches the library folders while Yorify is open: new, changed, moved or
//! deleted music files start an incremental rescan a moment after the last change.

use crate::scanner::AUDIO_EXTS;
use notify_debouncer_mini::notify::{RecommendedWatcher, RecursiveMode};
use notify_debouncer_mini::{new_debouncer, DebounceEventResult, DebouncedEventBatch, Debouncer};
use parking_lot::Mutex;
use std::path::Path;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Set when a cover picture changed, so the next scan tells the interface to reload artwork.
pub static COVERS_DIRTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Default)]
pub struct LibraryWatcher {
    inner: Mutex<Option<Debouncer<RecommendedWatcher>>>,
}

/// A change that can affect the library: a music file, or a folder (moved or deleted).
fn relevant(path: &Path) -> bool {
    match path.extension().and_then(|e| e.to_str()) {
        Some(ext) => {
            let ext = ext.to_ascii_lowercase();
            ext == "cue" || crate::container::is_container(path) || AUDIO_EXTS.contains(&ext.as_str()) || crate::scanner::is_audio(path)
        }
        None => true,
    }
}

impl LibraryWatcher {
    /// (Re)starts watching the current library folders.
    pub fn watch(&self, app: &AppHandle, folders: &[String]) {
        let handle = app.clone();
        let debouncer = new_debouncer(Duration::from_secs(2), move |res: DebounceEventResult| {
            let changed = match res {
                Ok(DebouncedEventBatch::Events(events)) => {
                    // A cover picture added, changed or removed: those albums get new artwork.
                    let mut pictures = false;
                    let state = handle.state::<crate::AppState>();
                    let mut dirs: Vec<&Path> = events
                        .iter()
                        .filter(|e| crate::scanner::is_image(&e.path))
                        .filter_map(|e| e.path.parent())
                        .collect();
                    dirs.sort();
                    dirs.dedup();
                    for d in dirs {
                        if crate::scanner::recheck_covers_in(&state.db, d).is_ok() {
                            pictures = true;
                        }
                    }
                    if pictures {
                        COVERS_DIRTY.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                    pictures || events.iter().any(|e| relevant(&e.path))
                }
                Ok(DebouncedEventBatch::Rescan) => true,
                Ok(_) => false,
                Err(e) => {
                    log::warn!("folder watcher: {e:?}");
                    false
                }
            };
            if changed {
                crate::commands::spawn_scan(&handle);
            }
        });
        let mut debouncer = match debouncer {
            Ok(d) => d,
            Err(e) => {
                log::warn!("can't watch the library folders: {e:?}");
                *self.inner.lock() = None;
                return;
            }
        };
        for f in folders {
            // A folder on a disconnected drive can't be watched; it's checked at the next start.
            if let Err(e) = debouncer
                .watcher()
                .watch(Path::new(f), RecursiveMode::Recursive)
            {
                log::warn!("can't watch {f}: {e:?}");
            }
        }
        *self.inner.lock() = Some(debouncer);
    }
}

pub fn rewatch(app: &AppHandle) {
    let state = app.state::<crate::AppState>();
    let folders = state.db.folders().unwrap_or_default();
    state.watcher.watch(app, &folders);
}
