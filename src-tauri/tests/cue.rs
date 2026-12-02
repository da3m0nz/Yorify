//! CUE sheets: one FLAC holding three tones (440 Hz, 1 kHz, 2 kHz; 3 s each)
//! and a sheet that splits it. Needs `ffmpeg`; skipped without it.

use rodio::Source;
use std::path::Path;
use std::process::Command;
use yorify_lib::{db::Db, decoder::AudioFile, scanner};

const RATE: usize = 44_100;

fn make_disc(dir: &Path) -> bool {
    let flac = dir.join("disc.flac");
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:duration=3:sample_rate=44100",
        ])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=1000:duration=3:sample_rate=44100",
        ])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=2000:duration=3:sample_rate=44100",
        ])
        .args(["-filter_complex", "[0][1][2]concat=n=3:v=0:a=1", "-ac", "2"])
        .arg(&flac)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    // The sheet names a .wav, as sheets made before converting a CD image to FLAC do.
    let sheet = "REM GENRE Test\nREM DATE 2001\nPERFORMER \"Cue Artist\"\nTITLE \"Cue Album\"\nFILE \"disc.wav\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Low\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Middle\"\n    INDEX 00 00:02:50\n    INDEX 01 00:03:00\n  TRACK 03 AUDIO\n    TITLE \"High\"\n    PERFORMER \"Guest\"\n    INDEX 01 00:06:00\n";
    std::fs::write(dir.join("disc.cue"), sheet).unwrap();
    ok
}

fn decode_all(mut f: AudioFile) -> Vec<f32> {
    let mut v = vec![];
    v.extend(&mut f);
    v
}

/// Zero crossings per second of the left channel: about twice the frequency.
fn crossings_per_sec(s: &[f32]) -> f64 {
    let left: Vec<f32> = s.iter().step_by(2).copied().collect();
    let n = left
        .windows(2)
        .filter(|w| (w[0] < 0.0) != (w[1] < 0.0))
        .count();
    n as f64 / (left.len() as f64 / RATE as f64)
}

#[test]
fn cue_sheet_splits_one_file_into_songs() {
    let tmp = std::env::temp_dir().join(format!("yorify-cue-{}", std::process::id()));
    let lib = tmp.join("lib/Cue Artist/Cue Album");
    std::fs::create_dir_all(&lib).unwrap();
    if !make_disc(&lib) {
        eprintln!("ffmpeg not available; skipping");
        return;
    }
    let db = Db::open(&tmp.join("t.db")).unwrap();
    let root = tmp.join("lib").to_string_lossy().to_string();
    let covers = tmp.join("covers");
    let s = scanner::scan(&db, std::slice::from_ref(&root), &covers, &|_| {}).unwrap();
    assert_eq!(s.found, 3, "three songs instead of one file: {s:?}");

    let albums = db.albums("title").unwrap();
    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].title, "Cue Album");
    assert_eq!(albums[0].artist, "Cue Artist");
    let (_, tracks) = db.album(albums[0].id).unwrap().unwrap();
    let got: Vec<_> = tracks
        .iter()
        .map(|t| {
            (
                t.track_no,
                t.title.as_str(),
                t.artist.as_str(),
                t.duration_ms,
            )
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (Some(1), "Low", "Cue Artist", 3000),
            (Some(2), "Middle", "Cue Artist", 3000),
            (Some(3), "High", "Guest", 3000),
        ]
    );

    // Each song decodes exactly its own range.
    let sources: Vec<_> = tracks
        .iter()
        .map(|t| db.track_source(t.id).unwrap().unwrap())
        .collect();
    assert!(sources.iter().all(|s| s.file.ends_with("disc.flac")));
    let parts: Vec<Vec<f32>> = sources
        .iter()
        .map(|s| decode_all(s.open().unwrap()))
        .collect();
    for (p, hz) in parts.iter().zip([440.0, 1000.0, 2000.0]) {
        assert_eq!(p.len(), 3 * RATE * 2, "3 s of stereo");
        let f = crossings_per_sec(p) / 2.0;
        assert!((f - hz).abs() < hz * 0.02, "expected {hz} Hz, got {f:.0}");
    }

    // Played one after another, the songs are the file, sample for sample (gapless).
    let whole = decode_all(AudioFile::open(Path::new(&sources[0].file)).unwrap());
    let joined: Vec<f32> = parts.concat();
    assert_eq!(joined.len(), whole.len());
    assert!(joined == whole, "CUE songs join without a gap or overlap");

    // Seeking inside a song stays inside it.
    let mut mid = sources[1].open().unwrap();
    mid.try_seek(std::time::Duration::from_secs(1)).unwrap();
    assert_eq!(mid.total_duration().unwrap().as_millis(), 3000);
    let rest = decode_all(mid);
    assert_eq!(rest.len(), 2 * RATE * 2);
    assert!((crossings_per_sec(&rest) / 2.0 - 1000.0).abs() < 20.0);

    // Rescanning changes nothing; editing the sheet updates the songs.
    let s2 = scanner::scan(&db, std::slice::from_ref(&root), &covers, &|_| {}).unwrap();
    assert_eq!(s2.updated, 0);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let sheet = std::fs::read_to_string(lib.join("disc.cue"))
        .unwrap()
        .replace("\"Middle\"", "\"Center\"");
    std::fs::write(lib.join("disc.cue"), sheet).unwrap();
    let s3 = scanner::scan(&db, std::slice::from_ref(&root), &covers, &|_| {}).unwrap();
    assert_eq!(s3.updated, 3);
    let (_, tracks) = db.album(albums[0].id).unwrap().unwrap();
    assert_eq!(tracks[1].title, "Center");
    let _ = std::fs::remove_dir_all(&tmp);
}
