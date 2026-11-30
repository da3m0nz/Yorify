//! End-to-end check of scanning, grouping, artwork, search and decoding.
//! Point YORIFY_TEST_LIB at a folder made by scripts/make-test-library.sh.

use rodio::Source;
use yorify_lib::{db::Db, decoder::AudioFile, scanner};
use std::path::PathBuf;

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

    let s = scanner::scan(&db, &[root.clone()], &covers, &|_| {}).unwrap();
    println!("first scan: {s:?}");
    assert_eq!(s.found, 10);
    assert_eq!(s.updated, 10);

    // Incremental rescan touches nothing.
    let s2 = scanner::scan(&db, &[root.clone()], &covers, &|_| {}).unwrap();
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
        4,
        "The Wall (2 discs) / بیداد / NoTags / Now Hits"
    );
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
    let ids = db.track_ids("title").unwrap();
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

    // Playlists.
    let pl = db.create_playlist("Mix").unwrap();
    db.add_to_playlist(pl, &ids[..3]).unwrap();
    db.remove_from_playlist(pl, 1).unwrap();
    assert_eq!(db.playlist_tracks(pl).unwrap().len(), 2);

    // Removing the folder removes its tracks on the next scan.
    db.remove_folder(&root).unwrap();
    let s3 = scanner::scan(&db, &[], &covers, &|_| {}).unwrap();
    assert_eq!(s3.removed, 10);
    assert_eq!(db.stats().unwrap().albums, 0);

    std::fs::remove_dir_all(&tmp).ok();
}
