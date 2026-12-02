//! Scale benchmark (ignored by default). Put template.mp3 (any short mp3) and
//! cover.jpg (any large jpeg) in YORIFY_BENCH_DIR, then:
//!   YORIFY_BENCH_DIR=/path/with/space cargo test --release --test bench -- --ignored --nocapture

use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::{Tag, TagType};
use std::path::PathBuf;
use std::time::Instant;
use yorify_lib::{db::Db, scanner};

const ALBUMS: usize = 2000;
const PER_ALBUM: usize = 10;

#[test]
#[ignore]
fn scan_20k_tracks() {
    let root = PathBuf::from(std::env::var("YORIFY_BENCH_DIR").expect("YORIFY_BENCH_DIR"));
    let lib = root.join("lib");
    let template = root.join("template.mp3"); // e.g. ffmpeg -f lavfi -i sine=d=0.3 -b:a 64k template.mp3
    let cover = root.join("cover.jpg");
    if !lib.exists() {
        let t0 = Instant::now();
        for a in 0..ALBUMS {
            let dir = lib
                .join(format!("Artist {}", a / 4))
                .join(format!("Album {a}"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::copy(&cover, dir.join("cover.jpg")).unwrap();
            for t in 0..PER_ALBUM {
                let p = dir.join(format!("{:02}.mp3", t + 1));
                std::fs::copy(&template, &p).unwrap();
                let mut tag = Tag::new(TagType::Id3v2);
                tag.set_title(format!(
                    "Song {t} of album {a} {}",
                    ["love", "night", "river", "gold", "rain"][t % 5]
                ));
                tag.set_artist(format!("Artist {}", a / 4));
                tag.set_album(format!("Album {a}"));
                tag.set_track((t + 1) as u32);
                tag.set_year(1970 + (a % 50) as u32);
                tag.save_to_path(&p, WriteOptions::default()).unwrap();
            }
        }
        println!(
            "generated {} files in {:?}",
            ALBUMS * PER_ALBUM,
            t0.elapsed()
        );
    }

    let dbp = root.join("bench.db");
    let _ = std::fs::remove_file(&dbp);
    let _ = std::fs::remove_dir_all(root.join("covers"));
    let db = Db::open(&dbp).unwrap();
    let roots = vec![lib.to_string_lossy().to_string()];

    let t0 = Instant::now();
    let last = std::sync::Mutex::new(("start", Instant::now()));
    let s = scanner::scan(&db, &roots, &root.join("covers"), &|p| {
        let mut l = last.lock().unwrap();
        if l.0 != p.phase {
            println!("  phase {:<8} took {:?}", l.0, l.1.elapsed());
            *l = (p.phase, Instant::now());
        }
    })
    .unwrap();
    println!(
        "FIRST SCAN   {:>6} files, {:>5} albums: {:?}",
        s.found,
        db.stats().unwrap().albums,
        t0.elapsed()
    );
    assert_eq!(s.found, ALBUMS * PER_ALBUM);

    let t0 = Instant::now();
    let s = scanner::scan(&db, &roots, &root.join("covers"), &|_| {}).unwrap();
    println!(
        "RESCAN       {:>6} files, {} changed: {:?}",
        s.found,
        s.updated,
        t0.elapsed()
    );

    let time = |label: &str, f: &mut dyn FnMut() -> usize| {
        let t0 = Instant::now();
        let mut n = 0;
        for _ in 0..20 {
            n = f();
        }
        println!(
            "{label:<34} {:>8.2} ms  ({n} rows)",
            t0.elapsed().as_secs_f64() * 1000.0 / 20.0
        );
    };
    time("all albums (sorted by artist)", &mut || {
        db.albums("artist").unwrap().len()
    });
    time("all artists", &mut || db.artists().unwrap().len());
    time("songs page 200 @ offset 15000", &mut || {
        db.tracks_page("title", &Default::default(), 15000, 200)
            .unwrap()
            .len()
    });
    time("all track ids (play all)", &mut || {
        db.track_ids("artist", &Default::default()).unwrap().len()
    });
    time("search 'riv'", &mut || db.search("riv").unwrap().0.len());
    time("search 'artist 12 gold'", &mut || {
        db.search("artist 12 gold").unwrap().0.len()
    });
    time("album detail", &mut || {
        db.album(db.albums("title").unwrap()[777].id)
            .unwrap()
            .unwrap()
            .1
            .len()
    });
    time("home: recently added", &mut || {
        db.recent_albums(18).unwrap().len()
    });
    let size = std::fs::metadata(&dbp).unwrap().len();
    let covers: u64 = std::fs::read_dir(root.join("covers"))
        .unwrap()
        .map(|e| e.unwrap().metadata().unwrap().len())
        .sum();
    println!(
        "database size {:.1} MB, artwork cache {:.1} MB",
        size as f64 / 1e6,
        covers as f64 / 1e6
    );
}
