//! Audio engine tests against a real output device, recording what comes out.
//! Needs PulseAudio with a null sink named `virt` (as default) and `parec`:
//!   YORIFY_ENGINE_LIB=/path cargo test --release --test engine -- --ignored --nocapture --test-threads 1
//! (Optimized, as the app runs: a debug build can't keep up with real time.)
//! The DoP test also needs YORIFY_TEST_LIB (it plays the test library's DSF file).
//! The library folder holds A/Alpha/01.flac (440 Hz, 5 s), B/Beta/01.flac (1 kHz, 5 s,
//! ReplayGain -6.02 dB) and G/Gap/01-02.flac (one 440 Hz tone split in two).

use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use yorify_lib::db::Db;
use yorify_lib::eq::{EqSettings, Equalizer};
use yorify_lib::player::{AudioSettings, Cmd, Player, PlayerState, Resume, RgMode};
use yorify_lib::scanner;

const RATE: f64 = 44_100.0;

fn setup() -> (Arc<Db>, Vec<(String, i64)>, PathBuf) {
    let lib = PathBuf::from(std::env::var("YORIFY_ENGINE_LIB").expect("YORIFY_ENGINE_LIB"));
    let tmp = std::env::temp_dir().join(format!(
        "yorify-engine-{}-{}",
        std::process::id(),
        fastrand::u32(..)
    ));
    std::fs::create_dir_all(&tmp).unwrap();
    let db = Arc::new(Db::open(&tmp.join("t.db")).unwrap());
    let root = lib.to_string_lossy().to_string();
    scanner::scan(&db, &[root], &tmp.join("covers"), &|_| {}).unwrap();
    let ids = db.track_ids("title", &Default::default()).unwrap();
    let names = db
        .tracks_by_ids(&ids)
        .unwrap()
        .into_iter()
        .map(|t| (t.title, t.id))
        .collect();
    (db, names, tmp)
}

fn id(names: &[(String, i64)], t: &str) -> i64 {
    names.iter().find(|(n, _)| n == t).unwrap().1
}

fn spawn(
    db: &Arc<Db>,
    audio: AudioSettings,
    resume: Option<Resume>,
) -> (Player, Arc<Mutex<Vec<PlayerState>>>) {
    let states = Arc::new(Mutex::new(Vec::new()));
    let s2 = states.clone();
    let p = Player::spawn(
        db.clone(),
        Equalizer::new(EqSettings::default()),
        1.0,
        audio,
        resume,
        move |s| s2.lock().unwrap().push(s.clone()),
    );
    (p, states)
}

fn record(path: &str) -> Child {
    let _ = std::fs::remove_file(path);
    Command::new("parec")
        .args([
            "-d",
            "virt.monitor",
            "--format=s16le",
            "--rate=44100",
            "--channels=1",
            "--file-format=wav",
            path,
        ])
        .spawn()
        .expect("parec")
}

fn stop_recording(mut c: Child) {
    let _ = Command::new("kill")
        .arg("-INT")
        .arg(c.id().to_string())
        .status();
    let _ = c.wait();
}

fn read_wav(path: &str) -> Vec<f64> {
    let b = std::fs::read(path).unwrap();
    let d = b.windows(4).position(|w| w == b"data").unwrap() + 8;
    b[d..]
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f64 / 32768.0)
        .collect()
}

/// Strength of one frequency in a window (Goertzel).
fn tone(x: &[f64], freq: f64) -> f64 {
    let w = 2.0 * std::f64::consts::PI * freq / RATE;
    let (mut s1, mut s2) = (0.0, 0.0);
    for &v in x {
        let s = v + 2.0 * w.cos() * s1 - s2;
        s2 = s1;
        s1 = s;
    }
    (s1 * s1 + s2 * s2 - 2.0 * w.cos() * s1 * s2).sqrt() / x.len() as f64 * 2.0
}

fn wait_until(
    states: &Arc<Mutex<Vec<PlayerState>>>,
    secs: u64,
    f: impl Fn(&PlayerState) -> bool,
) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if states.lock().unwrap().last().map(&f).unwrap_or(false) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn sound_span(x: &[f64]) -> (usize, usize) {
    let first = x.iter().position(|v| v.abs() > 0.02).unwrap_or(0);
    let last = x.iter().rposition(|v| v.abs() > 0.02).unwrap_or(0);
    (first, last)
}

#[test]
#[ignore]
fn crossfade_overlaps_unrelated_songs() {
    let (db, names, _tmp) = setup();
    let audio = AudioSettings {
        crossfade: 1.5,
        ..Default::default()
    };
    let (p, states) = spawn(&db, audio, None);
    let wav = "/tmp/claude-0/xfade.wav";
    let rec = record(wav);
    std::thread::sleep(Duration::from_millis(300));
    p.send(Cmd::PlayQueue {
        ids: vec![id(&names, "A440"), id(&names, "B1000")],
        start: 0,
        shuffle: false,
    });
    assert!(
        wait_until(&states, 15, |s| s.index == 1),
        "moved to the second song"
    );
    assert!(wait_until(&states, 15, |s| !s.playing), "finished");
    std::thread::sleep(Duration::from_millis(300));
    stop_recording(rec);

    let x = read_wav(wav);
    let (a, b) = sound_span(&x);
    let secs = (b - a) as f64 / RATE;
    println!("crossfade: sound for {secs:.2} s (two 5 s songs, 1.5 s overlap → 8.5 s)");
    assert!((secs - 8.5).abs() < 0.25, "{secs}");
    // In the middle of the overlap both tones are there; well before and after, only one.
    let at = |t: f64| &x[a + (t * RATE) as usize..a + ((t + 0.2) * RATE) as usize];
    let (mid_a, mid_b) = (tone(at(4.15), 440.0), tone(at(4.15), 1000.0));
    println!(
        "  at 2.0 s: 440 Hz {:.3}, 1 kHz {:.3}",
        tone(at(2.0), 440.0),
        tone(at(2.0), 1000.0)
    );
    println!("  overlap:  440 Hz {mid_a:.3}, 1 kHz {mid_b:.3}");
    println!(
        "  at 7.0 s: 440 Hz {:.3}, 1 kHz {:.3}",
        tone(at(7.0), 440.0),
        tone(at(7.0), 1000.0)
    );
    // Equal-power crossfade: halfway through, each song is at about 71% of its full level.
    let full = tone(at(2.0), 440.0);
    assert!(
        mid_a > full * 0.5 && mid_b > full * 0.5,
        "both songs audible during the crossfade"
    );
    assert!(tone(at(2.0), 1000.0) < full * 0.05 && tone(at(7.0), 440.0) < full * 0.05);
}

#[test]
#[ignore]
fn album_stays_gapless_with_crossfade_on() {
    let (db, names, _tmp) = setup();
    let audio = AudioSettings {
        crossfade: 2.0,
        ..Default::default()
    };
    let (p, states) = spawn(&db, audio, None);
    let wav = "/tmp/claude-0/gapxf.wav";
    let rec = record(wav);
    std::thread::sleep(Duration::from_millis(300));
    p.send(Cmd::PlayQueue {
        ids: vec![id(&names, "G1"), id(&names, "G2")],
        start: 0,
        shuffle: false,
    });
    assert!(wait_until(&states, 15, |s| s.index == 1));
    assert!(wait_until(&states, 15, |s| !s.playing));
    std::thread::sleep(Duration::from_millis(300));
    stop_recording(rec);
    let x = read_wav(wav);
    let (a, b) = sound_span(&x);
    let secs = (b - a) as f64 / RATE;
    // A continuous sine: no quiet run longer than a zero crossing, no jump.
    let amp = x[a..b].iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let quiet = x[a..b]
        .split(|v| v.abs() > amp * 0.1)
        .map(|r| r.len())
        .max()
        .unwrap_or(0);
    let jump = x[a..b]
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f64::max);
    let ideal = 2.0 * std::f64::consts::PI * 440.0 / RATE * amp;
    println!("gapless album: {secs:.2} s (expected 6), longest quiet run {quiet} samples, max jump {jump:.4} (ideal {ideal:.4})");
    assert!((secs - 6.0).abs() < 0.1);
    assert!(quiet < 5 && jump < ideal * 1.2);
}

#[test]
#[ignore]
fn replaygain_halves_the_level() {
    let (db, names, _tmp) = setup();
    let mut levels = vec![];
    for mode in [RgMode::Off, RgMode::Track] {
        let audio = AudioSettings {
            replaygain: mode,
            ..Default::default()
        };
        let (p, states) = spawn(&db, audio, None);
        let wav = format!("/tmp/claude-0/rg-{mode:?}.wav");
        p.send(Cmd::PlayQueue {
            ids: vec![id(&names, "B1000")],
            start: 0,
            shuffle: false,
        });
        assert!(wait_until(&states, 10, |s| s.playing && s.position_ms > 500));
        let rec = record(&wav);
        std::thread::sleep(Duration::from_millis(1500));
        stop_recording(rec);
        p.send(Cmd::Pause);
        let x = read_wav(&wav);
        let mid = &x[x.len() / 4..x.len() * 3 / 4];
        levels.push(tone(mid, 1000.0));
        println!(
            "{mode:?}: 1 kHz level {:.3}, gain {:?}",
            tone(mid, 1000.0),
            states.lock().unwrap().last().unwrap().gain_db
        );
        drop(p);
        std::thread::sleep(Duration::from_millis(300));
    }
    let db_change = 20.0 * (levels[1] / levels[0]).log10();
    println!("ReplayGain change: {db_change:.2} dB (tag says -6.02)");
    assert!((db_change + 6.02).abs() < 0.3);
}

#[test]
#[ignore]
fn resume_restores_song_and_position() {
    let (db, names, _tmp) = setup();
    let (p, states) = spawn(&db, AudioSettings::default(), None);
    let queue = vec![id(&names, "A440"), id(&names, "B1000")];
    p.send(Cmd::PlayQueue {
        ids: queue.clone(),
        start: 1,
        shuffle: false,
    });
    assert!(wait_until(&states, 10, |s| s.position_ms > 1500));
    p.send(Cmd::Pause);
    std::thread::sleep(Duration::from_millis(300));
    let before = states.lock().unwrap().last().unwrap().clone();
    drop(p); // closing the app saves the state
    std::thread::sleep(Duration::from_millis(300));

    let saved: Resume = serde_json::from_str(&db.get_setting("resume").unwrap()).unwrap();
    let (p2, states2) = spawn(&db, AudioSettings::default(), Some(saved));
    assert!(wait_until(&states2, 5, |s| s.track_id.is_some()));
    let after = states2.lock().unwrap().last().unwrap().clone();
    println!(
        "before: song {:?} at {} ms; after restart: song {:?} at {} ms, playing {}",
        before.track_id, before.position_ms, after.track_id, after.position_ms, after.playing
    );
    assert_eq!(after.track_id, before.track_id);
    assert!(after.position_ms.abs_diff(before.position_ms) < 300);
    assert!(!after.playing, "restored paused");
    // Pressing play continues from there.
    p2.send(Cmd::Toggle);
    assert!(
        wait_until(&states2, 5, |s| s.playing
            && s.position_ms >= before.position_ms + 1500),
        "position moves on after resuming: {:?}",
        states2.lock().unwrap().last().map(|s| s.position_ms)
    );
}

#[test]
#[ignore]
fn switch_device_keeps_position() {
    let devices = yorify_lib::output::list_devices();
    println!("devices: {devices:?}");
    assert!(!devices.is_empty());
    let (db, names, _tmp) = setup();
    let (p, states) = spawn(&db, AudioSettings::default(), None);
    p.send(Cmd::PlayQueue {
        ids: vec![id(&names, "A440")],
        start: 0,
        shuffle: false,
    });
    assert!(wait_until(&states, 10, |s| s.position_ms > 1500));
    let before = states.lock().unwrap().last().unwrap().clone();
    let other = devices
        .iter()
        .find(|d| Some(*d) != before.output_device.as_ref())
        .cloned();
    p.send(Cmd::SetAudio(AudioSettings {
        device: other.clone(),
        ..Default::default()
    }));
    assert!(wait_until(&states, 5, |s| s.output_device == other && s.playing));
    let after = states.lock().unwrap().last().unwrap().clone();
    println!(
        "device {:?} at {} ms → {:?} at {} ms",
        before.output_device, before.position_ms, after.output_device, after.position_ms
    );
    assert!(
        after.position_ms + 100 >= before.position_ms,
        "continued, didn't restart"
    );
}

#[test]
#[ignore]
fn recovers_when_the_device_stalls() {
    let (db, names, _tmp) = setup();
    let (p, states) = spawn(&db, AudioSettings::default(), None);
    p.send(Cmd::PlayQueue {
        ids: vec![id(&names, "A440")],
        start: 0,
        shuffle: false,
    });
    assert!(wait_until(&states, 10, |s| s.position_ms > 1000));
    // Stall the device, as an unplugged DAC would.
    Command::new("pactl")
        .args(["suspend-sink", "virt", "1"])
        .status()
        .unwrap();
    let stalled_at = states.lock().unwrap().last().unwrap().position_ms;
    std::thread::sleep(Duration::from_secs(1));
    Command::new("pactl")
        .args(["suspend-sink", "virt", "0"])
        .status()
        .unwrap();
    // The watchdog reopens the output and continues from where it stopped.
    let ok = wait_until(&states, 12, |s| {
        s.playing && s.position_ms > stalled_at + 1000
    });
    let last = states.lock().unwrap().last().unwrap().clone();
    println!(
        "stalled at {stalled_at} ms; now {} ms, playing {}",
        last.position_ms, last.playing
    );
    assert!(ok);
}

#[test]
#[ignore]
fn loudness_matches_ffmpeg() {
    let (db, names, _tmp) = setup();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let n = yorify_lib::loudness::analyze(&db, &cancel, &|_| {}).unwrap();
    println!("analyzed {n} songs (B1000 has tags and is skipped)");
    for t in ["A440", "G1", "G2"] {
        let (tg, tp, ag, _) = db.replaygain(id(&names, t)).unwrap();
        let path = db.track_path(id(&names, t)).unwrap().unwrap();
        let out = Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-hide_banner",
                "-i",
                &path,
                "-af",
                "ebur128",
                "-f",
                "null",
                "-",
            ])
            .output()
            .unwrap();
        let log = String::from_utf8_lossy(&out.stderr);
        let i = log.rfind("I:").unwrap();
        let lufs: f64 = log[i + 2..]
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let ffmpeg_gain = -18.0 - lufs;
        println!(
            "{t}: Yorify track gain {:.2} dB (peak {:.3}), album gain {:.2}; ffmpeg says {:.2} dB",
            tg.unwrap(),
            tp.unwrap(),
            ag.unwrap(),
            ffmpeg_gain
        );
        assert!((tg.unwrap() - ffmpeg_gain).abs() < 0.2);
    }
    // Tags are never overwritten.
    let (tg, ..) = db.replaygain(id(&names, "B1000")).unwrap();
    assert_eq!(tg, Some(-6.02));
}

#[test]
#[ignore]
fn position_advances_while_playing() {
    let (db, names, _tmp) = setup();
    let (p, states) = spawn(&db, AudioSettings::default(), None);
    p.send(Cmd::PlayQueue {
        ids: vec![id(&names, "A440")],
        start: 0,
        shuffle: false,
    });
    // An idle sound server can take a moment to start: measure once it plays.
    assert!(wait_until(&states, 5, |s| s.position_ms > 200));
    let p0 = states.lock().unwrap().last().unwrap().position_ms;
    std::thread::sleep(Duration::from_millis(2000));
    let p1 = states.lock().unwrap().last().unwrap().position_ms;
    assert!(
        (1700..=2300).contains(&(p1 - p0)),
        "moved {} ms in 2 s",
        p1 - p0
    );
}

fn crossings_hz(s: &[f64]) -> f64 {
    let n = s
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    n as f64 / 2.0 / (s.len() as f64 / RATE)
}

#[test]
#[ignore]
fn speed_keeps_pitch_and_moves_faster() {
    let (db, names, _tmp) = setup();
    let audio = AudioSettings {
        speed: 2.0,
        ..Default::default()
    };
    let (p, states) = spawn(&db, audio, None);
    let wav = "/tmp/claude-0/speed.wav";
    let rec = record(wav);
    std::thread::sleep(Duration::from_millis(300));
    p.send(Cmd::PlayQueue {
        ids: vec![id(&names, "A440")],
        start: 0,
        shuffle: false,
    });
    assert!(wait_until(&states, 5, |s| s.playing && s.position_ms > 200));
    let p0 = states.lock().unwrap().last().unwrap().position_ms;
    let t0 = Instant::now();
    std::thread::sleep(Duration::from_millis(1200));
    let pos = states.lock().unwrap().last().unwrap().position_ms - p0;
    let wall = t0.elapsed().as_millis() as u64;
    println!("in {wall} ms at 2×: moved {pos} ms");
    assert!(pos > wall * 12 / 10, "position runs faster than real time");
    // The 5 s song is over in about 2.5 s.
    assert!(wait_until(&states, 3, |s| !s.playing), "finished early");
    stop_recording(rec);
    let s = read_wav(wav);
    let start = s.iter().position(|v| v.abs() > 0.01).unwrap();
    let end = s.iter().rposition(|v| v.abs() > 0.01).unwrap();
    let secs = (end - start) as f64 / RATE;
    println!("a 5 s song sounded for {secs:.2} s");
    assert!((2.3..2.8).contains(&secs), "about 2.5 s at 2×");
    let hz = crossings_hz(&s[start + 2000..start + 20000]);
    println!("pitch at 2×: {hz:.1} Hz");
    assert!((hz - 440.0).abs() < 10.0, "pitch stays 440 Hz");
}

#[test]
#[ignore]
fn stop_after_current_waits_at_the_next_song() {
    let (db, names, _tmp) = setup();
    let (p, states) = spawn(&db, AudioSettings::default(), None);
    p.send(Cmd::PlayQueue {
        ids: vec![id(&names, "A440"), id(&names, "B1000")],
        start: 0,
        shuffle: false,
    });
    assert!(wait_until(&states, 5, |s| s.playing));
    p.send(Cmd::StopAfter(true));
    assert!(wait_until(&states, 2, |s| s.stop_after));
    assert!(
        wait_until(&states, 8, |s| !s.playing),
        "paused after the song"
    );
    let s = states.lock().unwrap().last().unwrap().clone();
    assert_eq!(s.index, 1, "waits at the next song");
    assert_eq!(s.position_ms, 0);
    assert!(!s.stop_after, "only once");
    // Play continues with the next song.
    p.send(Cmd::Toggle);
    assert!(wait_until(&states, 3, |s| s.playing
        && s.index == 1
        && s.position_ms > 200));
}

#[test]
#[ignore]
fn sleep_timer_fades_and_pauses() {
    let (db, names, _tmp) = setup();
    let (p, states) = spawn(&db, AudioSettings::default(), None);
    let wav = "/tmp/claude-0/sleep.wav";
    let rec = record(wav);
    std::thread::sleep(Duration::from_millis(300));
    p.send(Cmd::PlayQueue {
        ids: vec![id(&names, "A440"), id(&names, "B1000")],
        start: 0,
        shuffle: false,
    });
    assert!(wait_until(&states, 5, |s| s.playing));
    p.send(Cmd::Sleep(Some(4)));
    assert!(wait_until(&states, 2, |s| s.sleep_ms.is_some()));
    assert!(
        wait_until(&states, 5, |s| !s.playing),
        "paused by the timer"
    );
    assert!(states.lock().unwrap().last().unwrap().sleep_ms.is_none());
    stop_recording(rec);
    // Already fading: the last second before the pause is quieter than the first.
    let s = read_wav(wav);
    // A timer shorter than the fade starts quiet and keeps getting quieter.
    let start = s.iter().position(|v| v.abs() > 0.001).unwrap();
    let end = s.iter().rposition(|v| v.abs() > 0.001).unwrap();
    let w = RATE as usize / 4;
    assert!(end > start + 2 * w, "sound until the pause");
    let rms =
        |a: usize, b: usize| (s[a..b].iter().map(|v| v * v).sum::<f64>() / (b - a) as f64).sqrt();
    let first = rms(start, start + w);
    let last = rms(end - w, end);
    println!("level at start {first:.3}, before the pause {last:.3}");
    assert!(last < first * 0.9);
}

#[test]
#[ignore]
fn long_files_continue_where_they_were_left() {
    // A 21-minute file of near silence.
    let dir = std::env::temp_dir().join(format!("yorify-long-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("Book")).unwrap();
    let file = dir.join("Book/chapter.flac");
    let ok = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=200:duration=1260:sample_rate=8000",
            "-af",
            "volume=0.01",
        ])
        .arg(&file)
        .status()
        .unwrap()
        .success();
    assert!(ok, "ffmpeg");
    let db = Arc::new(Db::open(&dir.join("t.db")).unwrap());
    scanner::scan(
        &db,
        &[dir.to_string_lossy().to_string()],
        &dir.join("covers"),
        &|_| {},
    )
    .unwrap();
    let ids = db.track_ids("title", &Default::default()).unwrap();
    let (p, states) = spawn(&db, AudioSettings::default(), None);
    p.send(Cmd::PlayQueue {
        ids: ids.clone(),
        start: 0,
        shuffle: false,
    });
    assert!(wait_until(&states, 5, |s| s.playing));
    p.send(Cmd::Seek(600_000));
    assert!(wait_until(&states, 5, |s| s.position_ms >= 600_000));
    p.send(Cmd::Save);
    std::thread::sleep(Duration::from_millis(300));
    let saved = db.bookmark(ids[0], 20 * 60 * 1000).unwrap().unwrap();
    assert!((600_000..602_000).contains(&saved), "bookmark {saved}");
    // Playing the file again starts there.
    p.send(Cmd::PlayQueue {
        ids: ids.clone(),
        start: 0,
        shuffle: false,
    });
    std::thread::sleep(Duration::from_millis(500));
    let pos = states.lock().unwrap().last().unwrap().position_ms;
    assert!((600_000..603_000).contains(&pos), "continued at {pos}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore]
fn dsd_plays_as_dop_when_asked() {
    // The DSD file of the test library (YORIFY_TEST_LIB).
    let lib = PathBuf::from(std::env::var("YORIFY_TEST_LIB").expect("YORIFY_TEST_LIB"));
    let dir = std::env::temp_dir().join(format!("yorify-dop-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("D")).unwrap();
    std::fs::copy(lib.join("Format Test/Formats/03.dsf"), dir.join("D/03.dsf")).unwrap();
    let db = Arc::new(Db::open(&dir.join("t.db")).unwrap());
    scanner::scan(
        &db,
        &[dir.join("D").to_string_lossy().to_string()],
        &dir.join("covers"),
        &|_| {},
    )
    .unwrap();
    let ids = db.track_ids("title", &Default::default()).unwrap();
    for dop in [false, true] {
        let (p, states) = spawn(
            &db,
            AudioSettings {
                dop,
                ..Default::default()
            },
            None,
        );
        p.send(Cmd::PlayQueue {
            ids: ids.clone(),
            start: 0,
            shuffle: false,
        });
        assert!(
            wait_until(&states, 5, |s| s.playing && s.position_ms > 200),
            "plays (dop {dop})"
        );
        let s = states.lock().unwrap().last().unwrap().clone();
        println!("dop {dop}: output {:?} Hz, dop {}", s.output_rate, s.dop);
        assert_eq!(s.dop, dop);
        assert_eq!(s.output_rate, Some(if dop { 176_400 } else { 88_200 }));
        drop(p);
        std::thread::sleep(Duration::from_millis(300));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
