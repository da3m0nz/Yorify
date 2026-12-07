//! End-to-end check of scanning, grouping, artwork, search and decoding.
//! Point YORIFY_TEST_LIB at a folder made by scripts/make-test-library.sh.

use rodio::Source;
use std::path::PathBuf;
use yorify_lib::{db::Db, decoder::AudioFile, scanner};

fn lib_dir() -> Option<PathBuf> {
    std::env::var_os("YORIFY_TEST_LIB").map(PathBuf::from)
}

#[test]
fn scan_group_search_decode() {
    let Some(lib) = lib_dir() else {
        eprintln!("YORIFY_TEST_LIB not set; skipping");
        return;
    };
    let tmp = std::env::temp_dir().join(format!("yorify-test-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let db = Db::open(&tmp.join("t.db")).unwrap();
    let root = lib.to_string_lossy().to_string();
    db.add_folder(&root).unwrap();
    let covers = tmp.join("covers");

    let s = scanner::scan(&db, std::slice::from_ref(&root), &covers, &|_| {}).unwrap();
    println!("first scan: {s:?}");
    assert_eq!(s.found, 14);
    assert_eq!(s.updated, 14);

    // Incremental rescan touches nothing.
    let s2 = scanner::scan(&db, std::slice::from_ref(&root), &covers, &|_| {}).unwrap();
    assert_eq!(s2.updated, 0);

    let albums = db.albums("title").unwrap();
    for a in &albums {
        println!(
            "album {:>20} | {:<22} | {:>2} tracks | cover={} {:?} | {:?}",
            a.title, a.artist, a.track_count, a.has_cover, a.color, a.best_format
        );
    }
    assert_eq!(
        albums.len(),
        6,
        "The Wall (2 discs) / بیداد / NoTags / Now Hits / Formats / APE"
    );

    // WavPack, Opus and DSD: tags and audio properties.
    let formats = albums.iter().find(|a| a.title == "Formats").unwrap();
    let (_, ft) = db.album(formats.id).unwrap().unwrap();
    let got: Vec<_> = ft
        .iter()
        .map(|t| {
            (
                t.title.as_str(),
                t.codec.as_deref(),
                t.sample_rate,
                t.bit_depth,
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("WavPack Song", Some("WavPack"), Some(96_000), Some(24)),
            ("Opus Song", Some("Opus"), Some(48_000), None),
            ("DSD Song", Some("DSD"), Some(2_822_400), Some(1)),
        ]
    );
    assert_eq!(formats.best_format.as_deref(), Some("DSD64"));
    assert!(albums
        .iter()
        .any(|a| a.title == "APE" && a.best_format.as_deref() == Some("APE 16/44.1")));
    let wall = albums.iter().find(|a| a.title == "The Wall").unwrap();
    assert_eq!(wall.track_count, 4);
    assert!(wall.has_cover, "embedded art");
    assert_eq!(wall.best_format.as_deref(), Some("FLAC 24/96"));
    let bidad = albums.iter().find(|a| a.title == "بیداد").unwrap();
    assert!(bidad.has_cover, "folder cover.jpg");
    assert_eq!(bidad.artist, "محمدرضا شجریان");
    let hits = albums.iter().find(|a| a.title == "Now Hits").unwrap();
    assert_eq!(hits.track_count, 2, "compilation across folders");

    let (_, tracks) = db.album(wall.id).unwrap().unwrap();
    let order: Vec<_> = tracks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(order, ["Track 1-1", "Track 1-2", "Track 2-1", "Track 2-2"]);

    // Search: prefix, multi-word, Persian.
    let (t, _, _) = db.search("pink tra").unwrap();
    assert_eq!(t.len(), 4);
    let (t, al, ar) = db.search("شجر").unwrap();
    assert_eq!(t.len(), 3);
    assert_eq!(al.len(), 1);
    assert_eq!(ar.len(), 1);
    let (t, _, _) = db.search("mystery").unwrap();
    assert_eq!(t.len(), 1);

    // Every indexed file can be decoded by the playback engine.
    let ids = db.track_ids("title", &Default::default()).unwrap();
    for t in db.tracks_by_ids(&ids).unwrap() {
        let mut dec = AudioFile::open(std::path::Path::new(&t.path))
            .unwrap_or_else(|e| panic!("decode {}: {e}", t.path));
        let rate = dec.sample_rate();
        let ch = dec.channels() as usize;
        let total = dec.total_duration().expect("duration");
        assert!(
            (total.as_millis() as i64 - t.duration_ms).abs() < 100,
            "duration {total:?} vs {}",
            t.duration_ms
        );
        // Decode everything and compare with the expected length (gapless trimming).
        let samples = (&mut dec).count();
        let decoded_ms = samples as f64 / ch as f64 / rate as f64 * 1000.0;
        assert!(
            (decoded_ms - total.as_millis() as f64).abs() < 60.0,
            "{}: decoded {decoded_ms}ms vs {total:?}",
            t.path
        );
        // Seek to the middle and keep decoding.
        dec.try_seek(total / 2).unwrap();
        let rest = (&mut dec).count() as f64 / ch as f64 / rate as f64 * 1000.0;
        assert!(
            (rest - total.as_millis() as f64 / 2.0).abs() < 60.0,
            "{}: after seek {rest}ms",
            t.path
        );
        let n = samples;
        println!(
            "decoded {:<12} {:>6} Hz {:?} {:?}bit {}ms",
            t.codec.clone().unwrap_or_default(),
            rate,
            t.sample_rate,
            t.bit_depth,
            t.duration_ms
        );
        assert!(n > 0);
    }

    // Browsing by genre, decade and folder.
    let genres = db.genres().unwrap();
    let rock = genres.iter().find(|g| g.key == "Rock").unwrap();
    assert_eq!((rock.album_count, rock.track_count), (1, 4));
    let decades: Vec<String> = db.decades().unwrap().into_iter().map(|d| d.key).collect();
    assert!(
        decades.contains(&"1970".to_string()) && decades.contains(&"1980".to_string()),
        "{decades:?}"
    );
    assert_eq!(
        db.albums_where("decade", "1970").unwrap()[0].title,
        "The Wall"
    );
    let (subs, here) = db.folder(&root).unwrap();
    let names: Vec<&str> = subs.iter().map(|g| g.key.as_str()).collect();
    assert!(
        names.contains(&"Pink Floyd") && names.contains(&"Shajarian") && here.is_empty(),
        "{names:?}"
    );
    let (_, files) = db.folder(&format!("{root}/Shajarian/Bidad")).unwrap();
    assert_eq!(files.len(), 3);

    // Smart playlists.
    let hires: Vec<String> = db
        .smart_playlist("hires")
        .unwrap()
        .into_iter()
        .map(|t| t.title)
        .collect();
    assert_eq!(
        hires.len(),
        6,
        "4 FLAC 24/96, WavPack 24/96, DSD: {hires:?}"
    );
    assert_eq!(db.smart_playlist("never-played").unwrap().len(), 14);

    // Tag editing writes to the file and refreshes the library.
    let bidad = db.album(bidad.id).unwrap().unwrap().1;
    let first = bidad[0].clone();
    let edit = yorify_lib::tags::TagEdit {
        title: Some("بیداد ویرایش‌شده".into()),
        genre: Some("آواز".into()),
        ..Default::default()
    };
    let r = yorify_lib::tags::edit(&db, &covers, &[first.id], &edit, None).unwrap();
    assert_eq!((r.saved, r.failed.len()), (1, 0));
    let after = db.tracks_by_ids(&[first.id]).unwrap();
    assert_eq!(after[0].title, "بیداد ویرایش‌شده");
    let reread = yorify_lib::scanner::read_meta(std::path::Path::new(&first.path), 0, 0);
    assert_eq!(
        (reread.title.as_str(), reread.genre.as_deref()),
        ("بیداد ویرایش‌شده", Some("آواز"))
    );
    // Put it back (the test library is shared between runs).
    let undo = yorify_lib::tags::TagEdit {
        title: Some(first.title.clone()),
        genre: Some(String::new()),
        ..Default::default()
    };
    yorify_lib::tags::edit(&db, &covers, &[first.id], &undo, None).unwrap();
    assert_eq!(db.tracks_by_ids(&[first.id]).unwrap()[0].title, first.title);

    // Loudness analysis fills ReplayGain for every song that has none.
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let measured = yorify_lib::loudness::analyze(&db, &cancel, &|_| {}).unwrap();
    assert_eq!(measured, 14);
    assert_eq!(yorify_lib::loudness::pending(&db), 0);

    // Playlists.
    let pl = db.create_playlist("Mix").unwrap();
    db.add_to_playlist(pl, &ids[..3]).unwrap();
    db.remove_from_playlist(pl, 1).unwrap();
    assert_eq!(db.playlist_tracks(pl).unwrap().len(), 2);

    // Removing the folder removes its tracks on the next scan.
    db.remove_folder(&root).unwrap();
    let s3 = scanner::scan(&db, &[], &covers, &|_| {}).unwrap();
    assert_eq!(s3.removed, 14);
    assert_eq!(db.stats().unwrap().albums, 0);

    std::fs::remove_dir_all(&tmp).ok();
}

/// A file that stopped Yorify while its tags were read is skipped from then on
/// (indexed by its name only); the rest of the unfinished batch is read again.
#[test]
fn scan_recovers_after_a_crash() {
    let Some(lib) = lib_dir() else {
        eprintln!("YORIFY_TEST_LIB not set; skipping");
        return;
    };
    let tmp = std::env::temp_dir().join(format!("yorify-crash-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let db = Db::open(&tmp.join("t.db")).unwrap();
    let root = lib.join("Pink Floyd").to_string_lossy().to_string();
    let mut files: Vec<String> = walkdir::WalkDir::new(&root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && e.path().extension().is_some_and(|x| x == "flac" || x == "mp3"))
        .map(|e| e.path().to_string_lossy().to_string())
        .collect();
    files.sort();
    assert!(files.len() >= 2, "need two songs in {root}");
    let (bad, good) = (&files[0], &files[1]);
    // What a crash in the middle of reading `bad` leaves behind.
    std::fs::write(tmp.join("scan-read-batch.txt"), format!("{bad}\n{good}")).unwrap();
    std::fs::write(tmp.join("scan-read-current.txt"), bad).unwrap();

    let covers = tmp.join("covers");
    let s = scanner::scan(&db, std::slice::from_ref(&root), &covers, &|_| {}).unwrap();
    assert_eq!(s.updated, files.len());

    let row = |p: &str| -> (String, String) {
        db.conn
            .lock()
            .query_row("SELECT title, artist FROM tracks WHERE path = ?", [p], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
    };
    let stem = std::path::Path::new(bad).file_stem().unwrap().to_string_lossy().to_string();
    assert_eq!(row(bad), (stem, "Unknown Artist".to_string()));
    assert_ne!(row(good).1, "Unknown Artist");
    assert!(!tmp.join("scan-read-batch.txt").exists());
    assert!(!tmp.join("scan-read-current.txt").exists());
    assert_eq!(std::fs::read_to_string(tmp.join("scan-read-skip.txt")).unwrap(), *bad);
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn ratings_and_replaygain_go_into_the_files() {
    let Some(lib) = lib_dir() else {
        eprintln!("YORIFY_TEST_LIB not set; skipping");
        return;
    };
    let tmp = std::env::temp_dir().join(format!("yorify-stats-{}", std::process::id()));
    let music = tmp.join("music");
    std::fs::create_dir_all(&music).unwrap();
    for f in ["Shajarian/Bidad/01.mp3", "Pink Floyd/The Wall/CD1/01.flac", "Comp/B/2.ogg", "Format Test/Formats/01.wv"] {
        let name = f.replace('/', "_");
        std::fs::copy(lib.join(f), music.join(name)).unwrap();
    }
    let root = music.to_string_lossy().to_string();
    let scan = |name: &str| {
        let db = Db::open(&tmp.join(name)).unwrap();
        db.add_folder(&root).unwrap();
        scanner::scan(&db, std::slice::from_ref(&root), &tmp.join("covers"), &|_| {}).unwrap();
        db
    };
    let db = scan("a.db");
    let ids: Vec<i64> = {
        let c = db.conn.lock();
        let mut st = c.prepare("SELECT id FROM tracks ORDER BY path").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(ids.len(), 4);
    db.conn
        .lock()
        .execute(
            "UPDATE tracks SET rating = 4, play_count = 7, rg_track_gain = -3.21, rg_track_peak = 0.5,
             rg_album_gain = -4.5, rg_album_peak = 0.75",
            [],
        )
        .unwrap();
    let what = yorify_lib::tags::StatsWrite { replaygain: true, rating: true };
    let r = yorify_lib::tags::write_stats(&db, &tmp.join("covers"), &ids, what).unwrap();
    assert_eq!(r.saved, 4, "{:?}", r.failed);

    // A new library reads them back from the files.
    let db2 = scan("b.db");
    let c = db2.conn.lock();
    let mut st = c
        .prepare("SELECT path, rating, play_count, rg_track_gain, rg_album_peak FROM tracks ORDER BY path")
        .unwrap();
    let rows: Vec<(String, i64, i64, Option<f64>, Option<f64>)> = st
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for (path, rating, plays, gain, peak) in rows {
        assert_eq!(rating, 4, "{path}");
        assert_eq!(plays, 7, "{path}");
        assert!((gain.unwrap() + 3.21).abs() < 0.01, "{path}");
        assert!((peak.unwrap() - 0.75).abs() < 0.001, "{path}");
    }
    drop(st);
    drop(c);

    // Editing other tags keeps the rating.
    let mp3 = music.join("Shajarian_Bidad_01.mp3");
    let id: i64 = db2.conn.lock().query_row("SELECT id FROM tracks WHERE path = ?", [mp3.to_string_lossy()], |r| r.get(0)).unwrap();
    let edit = yorify_lib::tags::TagEdit { title: Some("Renamed".into()), ..Default::default() };
    yorify_lib::tags::edit(&db2, &tmp.join("covers"), &[id], &edit, None).unwrap();
    assert_eq!(yorify_lib::tags::read_popm(&mp3), Some((4, 7)));
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn checking_finds_a_cut_file_and_measures_range() {
    let Some(lib) = lib_dir() else {
        eprintln!("YORIFY_TEST_LIB not set; skipping");
        return;
    };
    let tmp = std::env::temp_dir().join(format!("yorify-check-{}", std::process::id()));
    let music = tmp.join("music");
    std::fs::create_dir_all(&music).unwrap();
    let good = music.join("good.flac");
    std::fs::copy(lib.join("Pink Floyd/The Wall/CD1/01.flac"), &good).unwrap();
    // The same file cut in half, as an interrupted copy leaves it.
    let bytes = std::fs::read(&good).unwrap();
    std::fs::write(music.join("cut.flac"), &bytes[..bytes.len() / 2]).unwrap();
    std::fs::write(music.join("noise.mp3"), vec![0x55u8; 4096]).unwrap();

    let db = Db::open(&tmp.join("t.db")).unwrap();
    let root = music.to_string_lossy().to_string();
    db.add_folder(&root).unwrap();
    scanner::scan(&db, std::slice::from_ref(&root), &tmp.join("covers"), &|_| {}).unwrap();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let s = yorify_lib::check::check(&db, None, &cancel, &|_| {}).unwrap();
    println!("{s:?}");
    let kinds: Vec<(String, String)> = s
        .problems
        .iter()
        .map(|p| (std::path::Path::new(&p.path).file_name().unwrap().to_string_lossy().to_string(), p.kind.clone()))
        .collect();
    assert!(kinds.iter().any(|(n, k)| n == "cut.flac" && k == "short"), "{kinds:?}");
    assert!(!kinds.iter().any(|(n, _)| n == "good.flac"), "{kinds:?}");
    let dr: Option<f64> = db
        .conn
        .lock()
        .query_row("SELECT dr FROM tracks WHERE path = ?", [good.to_string_lossy()], |r| r.get(0))
        .unwrap();
    assert!(dr.is_some());
    assert_eq!(yorify_lib::check::problems(&db).unwrap(), s.problems);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn waveform_is_measured_and_cached() {
    let Some(lib) = lib_dir() else {
        eprintln!("YORIFY_TEST_LIB not set; skipping");
        return;
    };
    let tmp = std::env::temp_dir().join(format!("yorify-wave-{}", std::process::id()));
    let src = yorify_lib::db::TrackSource {
        file: lib.join("Pink Floyd/The Wall/CD1/01.flac").to_string_lossy().to_string(),
        range: None,
    };
    let w = yorify_lib::waveform::waveform(&src, &tmp).unwrap();
    assert_eq!(w.len(), yorify_lib::waveform::POINTS);
    assert_eq!(*w.iter().max().unwrap(), 255);
    assert_eq!(std::fs::read_dir(&tmp).unwrap().count(), 1);
    assert_eq!(yorify_lib::waveform::waveform(&src, &tmp).unwrap(), w);
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn custom_fields_are_written_and_read() {
    let Some(lib) = lib_dir() else {
        eprintln!("YORIFY_TEST_LIB not set; skipping");
        return;
    };
    let tmp = std::env::temp_dir().join(format!("yorify-custom-{}", std::process::id()));
    let music = tmp.join("music");
    std::fs::create_dir_all(&music).unwrap();
    for f in ["Shajarian/Bidad/01.mp3", "Pink Floyd/The Wall/CD1/01.flac", "Comp/A/1.m4a", "Format Test/Formats/01.wv"] {
        std::fs::copy(lib.join(f), music.join(f.replace('/', "_"))).unwrap();
    }
    let db = Db::open(&tmp.join("t.db")).unwrap();
    let root = music.to_string_lossy().to_string();
    db.add_folder(&root).unwrap();
    scanner::scan(&db, std::slice::from_ref(&root), &tmp.join("covers"), &|_| {}).unwrap();
    let ids: Vec<i64> = {
        let c = db.conn.lock();
        let mut st = c.prepare("SELECT id FROM tracks").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
    };
    assert_eq!(ids.len(), 4);
    let edit = yorify_lib::tags::TagEdit { custom: Some(vec![("Mood".into(), "Calm".into())]), ..Default::default() };
    let r = yorify_lib::tags::edit(&db, &tmp.join("covers"), &ids, &edit, None).unwrap();
    assert_eq!(r.saved, 4, "{:?}", r.failed);
    for f in yorify_lib::tags::fields(&db, &ids).unwrap() {
        assert!(f.custom.contains(&("MOOD".to_string(), "Calm".to_string())), "{}: {:?}", f.path, f.custom);
    }
    // Other edits keep it.
    let edit = yorify_lib::tags::TagEdit { genre: Some("Ambient".into()), ..Default::default() };
    let r = yorify_lib::tags::edit(&db, &tmp.join("covers"), &ids, &edit, None).unwrap();
    assert_eq!(r.saved, 4, "{:?}", r.failed);
    for f in yorify_lib::tags::fields(&db, &ids).unwrap() {
        assert!(f.custom.contains(&("MOOD".to_string(), "Calm".to_string())), "{}: {:?}", f.path, f.custom);
    }
    let edit = yorify_lib::tags::TagEdit { custom: Some(vec![("Mood".into(), "".into())]), ..Default::default() };
    yorify_lib::tags::edit(&db, &tmp.join("covers"), &ids, &edit, None).unwrap();
    for f in yorify_lib::tags::fields(&db, &ids).unwrap() {
        assert!(!f.custom.iter().any(|(k, _)| k == "MOOD"), "{}: {:?}", f.path, f.custom);
    }
    // Undo brings it back.
    yorify_lib::tags::undo(&db, &tmp.join("covers")).unwrap();
    for f in yorify_lib::tags::fields(&db, &ids).unwrap() {
        assert!(f.custom.contains(&("MOOD".to_string(), "Calm".to_string())), "{}: {:?}", f.path, f.custom);
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn a_cue_sheet_inside_the_tags_splits_the_file() {
    use lofty::file::{AudioFile, TaggedFileExt};
    use lofty::tag::{ItemKey, ItemValue, TagItem};
    let Some(lib) = lib_dir() else {
        eprintln!("YORIFY_TEST_LIB not set; skipping");
        return;
    };
    let tmp = std::env::temp_dir().join(format!("yorify-embedded-{}", std::process::id()));
    let music = tmp.join("music");
    std::fs::create_dir_all(&music).unwrap();
    let file = music.join("whole.flac");
    std::fs::copy(lib.join("Pink Floyd/The Wall/CD1/01.flac"), &file).unwrap();
    let set_sheet = |sheet: Option<&str>| {
        let mut f = lofty::probe::Probe::open(&file).unwrap().read().unwrap();
        let tag = f.primary_tag_mut().unwrap();
        let k = ItemKey::Unknown("CUESHEET".into());
        tag.remove_key(&k);
        if let Some(s) = sheet {
            tag.insert_unchecked(TagItem::new(k, ItemValue::Text(s.into())));
        }
        f.save_to_path(&file, lofty::config::WriteOptions::default()).unwrap();
    };
    set_sheet(Some(
        "PERFORMER \"Band\"\nTITLE \"Live\"\nFILE \"whole.flac\" WAVE\n  TRACK 01 AUDIO\n    TITLE \"Intro\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Outro\"\n    INDEX 01 00:02:00\n",
    ));
    let db = Db::open(&tmp.join("t.db")).unwrap();
    let root = music.to_string_lossy().to_string();
    db.add_folder(&root).unwrap();
    let scan = || scanner::scan(&db, std::slice::from_ref(&root), &tmp.join("covers"), &|_| {}).unwrap();
    let paths = || -> Vec<(String, String)> {
        let c = db.conn.lock();
        let mut st = c.prepare("SELECT path, title FROM tracks ORDER BY path").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect()
    };
    scan();
    let p = paths();
    assert_eq!(p.len(), 2, "{p:?}");
    assert!(p[0].0.ends_with("whole.flac#1") && p[0].1 == "Intro", "{p:?}");
    assert!(p[1].0.ends_with("whole.flac#2") && p[1].1 == "Outro", "{p:?}");
    // Nothing changed: nothing is read or removed.
    let s = scan();
    assert_eq!((s.updated, s.removed), (0, 0));
    assert_eq!(paths().len(), 2);
    // The second song plays from 2 s.
    let id: i64 = db.conn.lock().query_row("SELECT id FROM tracks WHERE path LIKE '%#2'", [], |r| r.get(0)).unwrap();
    let src = db.track_source(id).unwrap().unwrap();
    assert_eq!(src.range, Some((150, 0)));
    // Without the sheet it is one song again.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    set_sheet(None);
    scan();
    let p = paths();
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].0.ends_with("whole.flac"), "{p:?}");
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn formats_through_ffmpeg() {
    if yorify_lib::ffmpeg::tools().is_none() {
        eprintln!("ffmpeg not installed; skipping");
        return;
    }
    let tmp = std::env::temp_dir().join(format!("yorify-ffmpeg-{}", std::process::id()));
    let music = tmp.join("music");
    std::fs::create_dir_all(&music).unwrap();
    for (name, codec) in [("a.tta", "tta"), ("b.wma", "wmav2"), ("c.ac3", "ac3"), ("d.mka", "flac")] {
        let ok = std::process::Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=5:sample_rate=44100"])
            .args(["-ac", "2", "-c:a", codec, "-metadata", "title=Tone", "-metadata", "artist=Tester", "-metadata", "album=Formats"])
            .arg(music.join(name))
            .status()
            .unwrap()
            .success();
        assert!(ok, "{name}");
    }
    let db = Db::open(&tmp.join("t.db")).unwrap();
    let root = music.to_string_lossy().to_string();
    db.add_folder(&root).unwrap();
    let s = scanner::scan(&db, std::slice::from_ref(&root), &tmp.join("covers"), &|_| {}).unwrap();
    assert_eq!(s.found, 4);
    let rows: Vec<(String, String, String, i64, String)> = {
        let c = db.conn.lock();
        let mut st = c.prepare("SELECT path, title, artist, duration_ms, codec FROM tracks ORDER BY path").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).unwrap().map(Result::unwrap).collect()
    };
    println!("{rows:?}");
    for (path, title, artist, ms, _) in &rows {
        // Raw AC3 has no tags; the others do.
        if !path.ends_with(".ac3") {
            assert_eq!((title.as_str(), artist.as_str()), ("Tone", "Tester"), "{path}");
        }
        assert!((*ms - 5000).abs() < 200, "{path}: {ms}");
        // Decodes to the end, and seeks.
        let mut f = AudioFile::open(std::path::Path::new(path)).unwrap();
        let rate = f.sample_rate() as usize;
        let n = (&mut f).count() / f.channels() as usize;
        assert!((n as i64 - 5 * rate as i64).abs() < rate as i64 / 5, "{path}: {n}");
        f.try_seek(std::time::Duration::from_secs(4)).unwrap();
        let rest = (&mut f).count() / f.channels() as usize;
        assert!((rest as i64 - rate as i64).abs() < rate as i64 / 5, "{path}: {rest}");
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
