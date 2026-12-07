//! Discord Rich Presence: shows the song that is playing on your Discord
//! profile ("Listening to Yorify"), through the Discord app's local IPC socket.
//! Nothing goes over the network from Yorify itself.
//!
//! The Discord application id comes from the DISCORD_CLIENT_ID environment
//! variable at build time (GitHub Actions: the repository variable or secret).
//! Without it the feature is off.
//!
//! Protocol: frames of [opcode u32 LE][length u32 LE][JSON]; opcode 0 is the
//! handshake, 1 a command, 2 close.

use crate::db::Db;
use crate::player::PlayerState;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const CLIENT_ID: Option<&str> = option_env!("DISCORD_CLIENT_ID");

pub fn available() -> bool {
    CLIENT_ID.is_some_and(|id| !id.trim().is_empty())
}

#[cfg(unix)]
type Pipe = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Pipe = std::fs::File;

/// Folders where the Discord app (also as Flatpak or Snap) puts its socket.
#[cfg(unix)]
fn candidates() -> Vec<std::path::PathBuf> {
    let mut bases: Vec<std::path::PathBuf> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(Into::into))
        .collect();
    bases.push("/tmp".into());
    let mut out = Vec::new();
    for b in bases {
        for sub in ["", "app/com.discordapp.Discord", "snap.discord", ".flatpak/dev.vencord.Vesktop/xdg-run"] {
            for i in 0..10 {
                out.push(b.join(sub).join(format!("discord-ipc-{i}")));
            }
        }
    }
    out
}

#[cfg(unix)]
fn connect() -> Option<Pipe> {
    candidates().into_iter().find_map(|p| Pipe::connect(p).ok())
}

#[cfg(windows)]
fn connect() -> Option<Pipe> {
    (0..10).find_map(|i| {
        std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(format!(r"\\?\pipe\discord-ipc-{i}"))
            .ok()
    })
}

fn send(pipe: &mut Pipe, op: u32, body: &Value) -> std::io::Result<()> {
    let data = body.to_string();
    let mut frame = Vec::with_capacity(8 + data.len());
    frame.extend_from_slice(&op.to_le_bytes());
    frame.extend_from_slice(&(data.len() as u32).to_le_bytes());
    frame.extend_from_slice(data.as_bytes());
    pipe.write_all(&frame)
}

fn recv(pipe: &mut Pipe) -> std::io::Result<(u32, Value)> {
    let mut head = [0u8; 8];
    pipe.read_exact(&mut head)?;
    let op = u32::from_le_bytes(head[0..4].try_into().unwrap());
    let len = u32::from_le_bytes(head[4..8].try_into().unwrap()) as usize;
    if len > 1 << 20 {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut body = vec![0u8; len];
    pipe.read_exact(&mut body)?;
    Ok((op, serde_json::from_slice(&body).unwrap_or(Value::Null)))
}

/// Opens the socket and says hello; Discord answers with a READY event.
fn open(client_id: &str) -> Option<Pipe> {
    let mut p = connect()?;
    #[cfg(unix)]
    let _ = p.set_read_timeout(Some(Duration::from_secs(5)));
    send(&mut p, 0, &json!({ "v": 1, "client_id": client_id })).ok()?;
    let (op, v) = recv(&mut p).ok()?;
    (op == 1 && v["evt"] == "READY").then_some(p)
}

/// What the profile shows for a song.
pub fn activity(title: &str, artist: &str, album: &str, position_ms: u64, duration_ms: u64, now_ms: u64) -> Value {
    // Discord wants 2–128 characters per text.
    let fit = |s: &str| {
        let mut t: String = s.chars().take(128).collect();
        while t.chars().count() < 2 {
            t.push(' ');
        }
        t
    };
    let start = now_ms.saturating_sub(position_ms);
    let mut a = json!({
        "type": 2,
        "details": fit(title),
        "state": fit(artist),
        "assets": { "large_image": "yorify", "large_text": fit(album) },
        "timestamps": { "start": start },
    });
    if duration_ms > 0 {
        a["timestamps"]["end"] = json!(start + duration_ms);
    }
    a
}

enum Msg {
    State(PlayerState),
    Enabled,
}

pub struct Presence {
    tx: Sender<Msg>,
    enabled: Arc<AtomicBool>,
}

impl Presence {
    pub fn start(db: Arc<Db>, enabled: bool) -> Arc<Self> {
        let (tx, rx) = channel::<Msg>();
        let on = Arc::new(AtomicBool::new(enabled));
        let flag = on.clone();
        std::thread::Builder::new()
            .name("discord".into())
            .spawn(move || {
                let Some(id) = CLIENT_ID.filter(|s| !s.trim().is_empty()) else { return };
                let mut pipe: Option<Pipe> = None;
                let mut last_try = Instant::now() - Duration::from_secs(60);
                let mut last_sent = Instant::now() - Duration::from_secs(60);
                // What the profile should show, and whether it's already shown.
                let mut want: Option<Value> = None;
                let mut shown = true;
                let mut song: Option<(i64, String, String, String)> = None;
                let mut prev: Option<(Option<i64>, bool, u64)> = None;
                let mut nonce = 0u64;
                loop {
                    match rx.recv_timeout(Duration::from_secs(2)) {
                        Ok(Msg::Enabled) => shown = false,
                        Ok(Msg::State(s)) => {
                            // Only a new song, pause/play or a jump changes the profile.
                            let jumped = prev.is_some_and(|(id, playing, pos)| {
                                id == s.track_id && playing && s.playing && s.position_ms.abs_diff(pos) > 30_000
                            });
                            let key = (s.track_id, s.playing, s.position_ms);
                            let changed = prev.is_none_or(|(id, playing, _)| id != s.track_id || playing != s.playing) || jumped;
                            prev = Some(key);
                            if !changed {
                                continue;
                            }
                            want = match (s.playing, s.track_id) {
                                (true, Some(tid)) => {
                                    if song.as_ref().is_none_or(|x| x.0 != tid) {
                                        song = db.tracks_by_ids(&[tid]).ok().and_then(|v| v.into_iter().next()).map(|t| {
                                            (tid, t.title, t.artist, t.album)
                                        });
                                    }
                                    song.as_ref().map(|(_, title, artist, album)| {
                                        let now = std::time::SystemTime::now()
                                            .duration_since(std::time::UNIX_EPOCH)
                                            .map(|d| d.as_millis() as u64)
                                            .unwrap_or(0);
                                        let speed = if s.speed > 0.0 { s.speed as f64 } else { 1.0 };
                                        activity(
                                            title,
                                            artist,
                                            album,
                                            (s.position_ms as f64 / speed) as u64,
                                            (s.duration_ms as f64 / speed) as u64,
                                            now,
                                        )
                                    })
                                }
                                _ => None,
                            };
                            shown = false;
                        }
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    if shown {
                        continue;
                    }
                    let enabled = flag.load(Ordering::Relaxed);
                    if !enabled && pipe.is_none() {
                        shown = true;
                        continue;
                    }
                    // Discord allows about five updates in 20 seconds.
                    if last_sent.elapsed() < Duration::from_secs(4) {
                        continue;
                    }
                    if pipe.is_none() && last_try.elapsed() > Duration::from_secs(15) {
                        last_try = Instant::now();
                        pipe = open(id);
                    }
                    let Some(p) = pipe.as_mut() else { continue };
                    nonce += 1;
                    let activity = if enabled { want.clone().unwrap_or(Value::Null) } else { Value::Null };
                    let cmd = json!({
                        "cmd": "SET_ACTIVITY",
                        "args": { "pid": std::process::id(), "activity": activity },
                        "nonce": nonce.to_string(),
                    });
                    match send(p, 1, &cmd).and_then(|_| recv(p)) {
                        Ok(_) => {
                            shown = true;
                            last_sent = Instant::now();
                            if !enabled {
                                // Turned off: say goodbye and let go of the socket.
                                let _ = send(p, 2, &json!({}));
                                pipe = None;
                            }
                        }
                        // Discord was closed; try again later.
                        Err(_) => pipe = None,
                    }
                }
            })
            .ok();
        Arc::new(Presence { tx, enabled: on })
    }

    pub fn on_state(&self, s: &PlayerState) {
        if available() {
            let _ = self.tx.send(Msg::State(s.clone()));
        }
    }

    pub fn set_enabled(&self, on: bool) {
        self.enabled.store(on, Ordering::Relaxed);
        let _ = self.tx.send(Msg::Enabled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_fits_discord() {
        let a = activity("A", "Artist", &"x".repeat(300), 30_000, 200_000, 1_000_000);
        assert_eq!(a["type"], 2);
        assert_eq!(a["details"], "A ");
        assert_eq!(a["assets"]["large_text"].as_str().unwrap().chars().count(), 128);
        assert_eq!(a["timestamps"]["start"], 970_000);
        assert_eq!(a["timestamps"]["end"], 1_170_000);
    }

    /// A pretend Discord app: checks the handshake and the activity frames.
    #[cfg(unix)]
    #[test]
    fn talks_to_discord() {
        use std::os::unix::net::UnixListener;
        let dir = std::env::temp_dir().join(format!("yorify-discord-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let sock = dir.join("discord-ipc-0");
        let _ = std::fs::remove_file(&sock);
        let listener = UnixListener::bind(&sock).unwrap();
        let server = std::thread::spawn(move || {
            let (mut c, _) = listener.accept().unwrap();
            let (op, hello) = recv(&mut c).unwrap();
            assert_eq!(op, 0);
            assert_eq!(hello["client_id"], "123");
            send(&mut c, 1, &json!({ "cmd": "DISPATCH", "evt": "READY" })).unwrap();
            let (op, cmd) = recv(&mut c).unwrap();
            send(&mut c, 1, &json!({ "cmd": "SET_ACTIVITY", "nonce": cmd["nonce"] })).unwrap();
            (op, cmd)
        });
        // Only this test sets it; the folder holds nothing but our socket.
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        let mut p = open("123").expect("handshake");
        let a = activity("Song", "Band", "Record", 0, 1000, 5000);
        let cmd = json!({ "cmd": "SET_ACTIVITY", "args": { "pid": 1, "activity": a }, "nonce": "1" });
        send(&mut p, 1, &cmd).unwrap();
        let (op, reply) = recv(&mut p).unwrap();
        assert_eq!((op, reply["nonce"].as_str()), (1, Some("1")));
        let (op, got) = server.join().unwrap();
        assert_eq!(op, 1);
        assert_eq!(got["args"]["activity"]["details"], "Song");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
