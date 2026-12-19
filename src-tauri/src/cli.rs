//! Command-line control, for scripts and keyboard tools:
//! `yorify --play-pause`, `--next`, `--volume 50`, or song and folder paths to play.
//! A second launch hands its arguments to the running Yorify (single instance).

use crate::player::Cmd;
use crate::AppState;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

/// Paths given on the command line, waiting for the interface to play them.
static PENDING: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[derive(Debug, PartialEq)]
pub enum Action {
    Cmd(&'static str),
    Volume(f32),
    SeekBy(i64),
    Show,
    Mini,
    Quit,
    Paths(Vec<String>),
}

/// Reads the arguments (without the program name). Unknown flags are ignored.
pub fn parse(args: &[String]) -> Vec<Action> {
    let mut out = vec![];
    let mut paths = vec![];
    let mut it = args.iter().peekable();
    while let Some(a) = it.next() {
        let flag = a.trim_start_matches('-').to_ascii_lowercase();
        if !a.starts_with('-') {
            paths.push(a.clone());
            continue;
        }
        match flag.as_str() {
            "play" => out.push(Action::Cmd("play")),
            "pause" => out.push(Action::Cmd("pause")),
            "play-pause" | "toggle" => out.push(Action::Cmd("toggle")),
            "next" => out.push(Action::Cmd("next")),
            "prev" | "previous" => out.push(Action::Cmd("prev")),
            "stop" => out.push(Action::Cmd("stop")),
            "show" => out.push(Action::Show),
            "mini" => out.push(Action::Mini),
            "quit" | "exit" => out.push(Action::Quit),
            "volume" => {
                if let Some(v) = it.peek().and_then(|v| v.trim_end_matches('%').parse::<f32>().ok()) {
                    it.next();
                    out.push(Action::Volume((v / 100.0).clamp(0.0, 1.0)));
                }
            }
            "forward" | "back" => {
                let secs = it.peek().and_then(|v| v.parse::<i64>().ok()).unwrap_or(10);
                if it.peek().is_some_and(|v| v.parse::<i64>().is_ok()) {
                    it.next();
                }
                out.push(Action::SeekBy(if flag == "back" { -secs * 1000 } else { secs * 1000 }));
            }
            _ => {}
        }
    }
    if !paths.is_empty() {
        out.push(Action::Paths(paths));
    }
    out
}

/// Carries out the arguments. `running` is false for the first launch, where
/// only paths make sense (the window is shown anyway).
pub fn run(app: &AppHandle, args: &[String], running: bool) {
    let actions = parse(args);
    let state = app.state::<AppState>();
    let mut quiet = false;
    for a in actions {
        match a {
            Action::Cmd(c) => {
                quiet = true;
                let cmd = match c {
                    "play" => Cmd::Play,
                    "pause" | "stop" => Cmd::Pause,
                    "toggle" => Cmd::Toggle,
                    "next" => Cmd::Next,
                    _ => Cmd::Prev,
                };
                state.player.send(cmd);
            }
            Action::Volume(v) => {
                quiet = true;
                state.player.send(Cmd::Volume(v));
            }
            Action::SeekBy(ms) => {
                quiet = true;
                state.player.send(Cmd::SeekBy(ms));
            }
            Action::Show => crate::tray::show_main(app),
            Action::Mini => {
                quiet = true;
                crate::tray::toggle_mini(app);
            }
            Action::Quit => app.exit(0),
            Action::Paths(p) => {
                PENDING.lock().unwrap().extend(p);
                let _ = app.emit("cli-open", ());
                if running {
                    crate::tray::show_main(app);
                }
                quiet = true;
            }
        }
    }
    // A plain second launch (no arguments) brings Yorify forward, as before.
    if running && !quiet {
        crate::tray::show_main(app);
    }
}

/// Paths from the command line that haven't been played yet.
#[tauri::command]
pub fn take_cli_paths() -> Vec<String> {
    std::mem::take(&mut *PENDING.lock().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Vec<Action> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn reads_flags_and_paths() {
        assert_eq!(p(&["--play-pause"]), vec![Action::Cmd("toggle")]);
        assert_eq!(p(&["--NEXT", "--volume", "35%"]), vec![Action::Cmd("next"), Action::Volume(0.35)]);
        assert_eq!(p(&["--back"]), vec![Action::SeekBy(-10_000)]);
        assert_eq!(p(&["--forward", "30"]), vec![Action::SeekBy(30_000)]);
        assert_eq!(p(&["--autostart"]), vec![]);
        assert_eq!(p(&["/m/a.flac", "--play"]), vec![Action::Cmd("play"), Action::Paths(vec!["/m/a.flac".into()])]);
        assert_eq!(p(&["--volume", "500"]), vec![Action::Volume(1.0)]);
    }
}
