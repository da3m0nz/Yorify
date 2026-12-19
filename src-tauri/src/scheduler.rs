//! The scheduler: actions at a time of day, after a while, at the end of
//! the queue or when a conversion finishes. Actions: pause (with a fade),
//! play (an alarm clock, with the volume rising slowly), quit Yorify, or
//! put the computer to sleep, hibernate or shut it down.
//!
//! It runs in its own thread, so it works while the window is closed to the
//! tray. Alarms can wake a sleeping computer on Windows and macOS (wake.rs).

use crate::db::Db;
use crate::player::{Cmd, Shared};
use chrono::{Datelike, Local, Timelike};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Task {
    pub id: u64,
    pub enabled: bool,
    /// "time", "delay", "queue-end" or "convert-end".
    pub trigger: String,
    /// "HH:MM" for "time".
    pub time: String,
    /// Weekdays for "time" (0 = Sunday); empty runs once.
    pub days: Vec<u8>,
    /// Minutes for "delay".
    pub minutes: u32,
    /// When a "delay" task was turned on (Unix seconds).
    pub armed_at: Option<i64>,
    /// "pause", "play", "quit", "sleep", "hibernate" or "shutdown".
    pub action: String,
    /// Fade the music out first (all actions but "play").
    pub fade: bool,
    /// "play": a playlist to start (else the queue continues).
    pub playlist: Option<i64>,
    /// "play": the volume to reach, 0..1.
    pub volume: f32,
    /// "play": seconds for the volume to rise.
    pub ramp_secs: u32,
    /// The minute it last ran, so a time task runs once in its minute.
    pub last_run: Option<String>,
    /// "play" at a time: wake the computer from sleep for it (wake.rs).
    pub wake: bool,
}

impl Default for Task {
    fn default() -> Self {
        Task {
            id: 0,
            enabled: true,
            trigger: "time".into(),
            time: "07:00".into(),
            days: vec![],
            minutes: 30,
            armed_at: None,
            action: "pause".into(),
            fade: true,
            playlist: None,
            volume: 0.6,
            ramp_secs: 60,
            last_run: None,
            wake: true,
        }
    }
}

pub struct Scheduler {
    pub tasks: Mutex<Vec<Task>>,
}

impl Scheduler {
    pub fn load(db: &Db) -> Arc<Self> {
        let tasks: Vec<Task> = db
            .get_setting("schedule")
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        crate::wake::update(&tasks, false);
        Arc::new(Scheduler {
            tasks: Mutex::new(tasks),
        })
    }

    pub fn set(&self, db: &Db, mut tasks: Vec<Task>) -> rusqlite::Result<()> {
        let now = chrono::Utc::now().timestamp();
        {
            let old = self.tasks.lock();
            for (i, t) in tasks.iter_mut().enumerate() {
                if t.id == 0 {
                    t.id = now as u64 * 100 + i as u64;
                }
                t.volume = if t.volume.is_finite() { t.volume.clamp(0.05, 1.0) } else { 0.6 };
                t.ramp_secs = t.ramp_secs.min(600);
                t.minutes = t.minutes.clamp(1, 24 * 60);
                // A delay starts counting when it is turned on or changed.
                let before = old.iter().find(|o| o.id == t.id);
                let changed = before.is_none_or(|o| !o.enabled || o.minutes != t.minutes || o.trigger != t.trigger);
                if t.trigger == "delay" {
                    if !t.enabled {
                        t.armed_at = None;
                    } else if changed || t.armed_at.is_none() {
                        t.armed_at = Some(now);
                    }
                }
            }
        }
        crate::wake::update(&tasks, true);
        *self.tasks.lock() = tasks;
        self.save(db)
    }

    fn save(&self, db: &Db) -> rusqlite::Result<()> {
        let json = serde_json::to_string(&*self.tasks.lock()).unwrap_or_default();
        db.set_setting("schedule", &json)
    }
}

/// Puts the computer to sleep, hibernates it or shuts it down.
fn power(action: &str) {
    use std::process::Command;
    let cmd: Option<(&str, Vec<&str>)> = if cfg!(windows) {
        match action {
            "sleep" => Some(("rundll32.exe", vec!["powrprof.dll,SetSuspendState", "0,1,0"])),
            "hibernate" => Some(("shutdown", vec!["/h"])),
            "shutdown" => Some(("shutdown", vec!["/s", "/t", "0"])),
            _ => None,
        }
    } else if cfg!(target_os = "macos") {
        match action {
            "sleep" | "hibernate" => Some(("pmset", vec!["sleepnow"])),
            "shutdown" => Some(("osascript", vec!["-e", "tell application \"System Events\" to shut down"])),
            _ => None,
        }
    } else {
        match action {
            "sleep" => Some(("systemctl", vec!["suspend"])),
            "hibernate" => Some(("systemctl", vec!["hibernate"])),
            "shutdown" => Some(("systemctl", vec!["poweroff"])),
            _ => None,
        }
    };
    if let Some((prog, args)) = cmd {
        if let Err(e) = Command::new(prog).args(args).spawn() {
            log::warn!("{action}: {e}");
        }
    }
}

const FADE_SECS: u64 = 10;

fn run_task(app: &AppHandle, t: &Task, tx: &Sender<Cmd>, shared: &Arc<Mutex<Shared>>, db: &Db) {
    log::info!("scheduled: {} ({})", t.action, t.trigger);
    let _ = app.emit("schedule-ran", t.clone());
    if t.action == "play" {
        let target = t.volume.clamp(0.05, 1.0);
        let ramp = t.ramp_secs;
        if ramp > 0 {
            let _ = tx.send(Cmd::Volume(0.02));
        } else {
            let _ = tx.send(Cmd::Volume(target));
        }
        let ids = t
            .playlist
            .and_then(|p| db.playlist_tracks(p).ok())
            .map(|v| v.into_iter().map(|x| x.id).collect::<Vec<_>>())
            .filter(|v| !v.is_empty());
        match ids {
            Some(ids) => {
                let _ = tx.send(Cmd::PlayQueue {
                    ids,
                    start: 0,
                    shuffle: false,
                });
            }
            None => {
                let _ = tx.send(Cmd::Play);
            }
        }
        if ramp > 0 {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let steps = (ramp * 4).max(1);
                for i in 1..=steps {
                    std::thread::sleep(Duration::from_millis(250));
                    let f = i as f32 / steps as f32;
                    // Loudness grows with the square of the setting: rise smoothly.
                    let _ = tx.send(Cmd::Volume((target * f * f).max(0.02)));
                }
            });
        }
        return;
    }
    // Everything else stops the music first.
    let playing = shared.lock().state.playing;
    if playing {
        if t.fade {
            let _ = tx.send(Cmd::Sleep(Some(FADE_SECS)));
            std::thread::sleep(Duration::from_secs(FADE_SECS + 1));
        } else {
            let _ = tx.send(Cmd::Pause);
        }
    }
    match t.action.as_str() {
        "quit" => {
            let _ = tx.send(Cmd::Save);
            std::thread::sleep(Duration::from_millis(300));
            app.exit(0);
        }
        "sleep" | "hibernate" | "shutdown" => {
            let _ = tx.send(Cmd::Save);
            std::thread::sleep(Duration::from_millis(300));
            power(&t.action);
        }
        _ => {}
    }
}

/// Checks the tasks once a second.
pub fn start(
    app: AppHandle,
    sched: Arc<Scheduler>,
    db: Arc<Db>,
    tx: Sender<Cmd>,
    shared: Arc<Mutex<Shared>>,
    converting: Arc<AtomicBool>,
) {
    std::thread::Builder::new()
        .name("scheduler".into())
        .spawn(move || {
            let mut was_converting = false;
            // (playing, near the end of the last song in the queue)
            let mut last_play = (false, false);
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let now = Local::now();
                let minute = now.format("%Y-%m-%d %H:%M").to_string();
                let hhmm = format!("{:02}:{:02}", now.hour(), now.minute());
                let weekday = now.weekday().num_days_from_sunday() as u8;

                let conv = converting.load(Ordering::Relaxed);
                let convert_ended = was_converting && !conv;
                was_converting = conv;

                let (playing, at_end) = {
                    let s = &shared.lock().state;
                    let last = s.queue_len > 0 && s.index + 1 >= s.queue_len;
                    let near = s.duration_ms > 0 && s.position_ms + 2500 >= s.duration_ms;
                    (s.playing, last && near && s.repeat == crate::player::Repeat::Off)
                };
                let queue_ended = last_play.0 && last_play.1 && !playing;
                last_play = (playing, at_end);

                let unix = chrono::Utc::now().timestamp();
                let mut due = vec![];
                let mut changed = false;
                {
                    let mut tasks = sched.tasks.lock();
                    for t in tasks.iter_mut().filter(|t| t.enabled) {
                        let fire = match t.trigger.as_str() {
                            "time" => {
                                t.time == hhmm
                                    && t.last_run.as_deref() != Some(&minute)
                                    && (t.days.is_empty() || t.days.contains(&weekday))
                            }
                            "delay" => t
                                .armed_at
                                .is_some_and(|a| unix >= a + t.minutes as i64 * 60),
                            "queue-end" => queue_ended,
                            "convert-end" => convert_ended,
                            _ => false,
                        };
                        if !fire {
                            continue;
                        }
                        t.last_run = Some(minute.clone());
                        // One-time tasks turn themselves off.
                        if t.trigger == "delay" || (t.trigger == "time" && t.days.is_empty()) {
                            t.enabled = false;
                            t.armed_at = None;
                        }
                        changed = true;
                        due.push(t.clone());
                    }
                }
                if changed {
                    // The next alarm's wake-up (Windows; macOS keeps its own).
                    crate::wake::update(&sched.tasks.lock(), false);
                    let _ = sched.save(&db);
                    let _ = app.emit("schedule-changed", ());
                }
                for t in due {
                    let (app, tx, shared, db) = (app.clone(), tx.clone(), shared.clone(), db.clone());
                    std::thread::spawn(move || run_task(&app, &t, &tx, &shared, &db));
                }
            }
        })
        .expect("spawn scheduler");
}
