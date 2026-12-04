//! Converting songs of the test library (YORIFY_TEST_LIB) to MP3, FLAC and WAV,
//! then reading the results back as a library of their own.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use yorify_lib::{
    convert::{self, Format},
    db::{Db, SongFilter},
    decoder::AudioFile,
    scanner,
};

#[test]
fn converts_to_mp3_flac_and_wav() {
    let Some(src) = std::env::var_os("YORIFY_TEST_LIB").map(PathBuf::from) else {
        eprintln!("YORIFY_TEST_LIB not set; skipping");
        return;
    };
    let tmp = std::env::temp_dir().join(format!("yorify-convert-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let db = Db::open(&tmp.join("t.db")).unwrap();
    let root = src.to_string_lossy().to_string();
    let covers = tmp.join("covers");
    scanner::scan(&db, std::slice::from_ref(&root), &covers, &|_| {}).unwrap();
    let ids = db.track_ids("title", &SongFilter::default()).unwrap();
    let originals = db.tracks_by_ids(&ids).unwrap();

    for (format, name) in [
        (Format::Mp3V0, "mp3"),
        (Format::Flac, "flac"),
        (Format::Wav, "wav"),
        (Format::Opus, "opus"),
        (Format::Ogg, "ogg"),
    ] {
        let dest = tmp.join(name);
        let done = convert::convert(
            &db,
            &covers,
            &ids,
            format,
            &dest,
            "{albumartist}/{album}/{track} {title}",
            &convert::Options::default(),
            &AtomicBool::new(false),
            &|_| {},
        )
        .unwrap();
        println!(
            "{name}: {} converted, {} skipped, failed {:?}",
            done.converted, done.skipped, done.failed
        );
        assert!(done.failed.is_empty(), "{name}: {:?}", done.failed);
        assert_eq!(done.converted, ids.len());

        // Read the results back.
        let out = Db::open(&tmp.join(format!("{name}.db"))).unwrap();
        let s = scanner::scan(
            &out,
            &[dest.to_string_lossy().to_string()],
            &tmp.join(format!("{name}-covers")),
            &|_| {},
        )
        .unwrap();
        assert_eq!(s.found, ids.len(), "{name}: every song is there");
        let converted = out
            .tracks_by_ids(&out.track_ids("title", &SongFilter::default()).unwrap())
            .unwrap();
        for o in &originals {
            let c = converted
                .iter()
                .find(|c| c.title == o.title && c.artist == o.artist)
                .unwrap_or_else(|| {
                    let have: Vec<_> = converted
                        .iter()
                        .map(|c| (&c.title, &c.artist, &c.path))
                        .collect();
                    panic!(
                        "{name}: {} by {} is missing; have {have:#?}",
                        o.title, o.artist
                    )
                });
            // Lossy sources may carry encoder delay their file doesn't mark for trimming
            // (it depends on the ffmpeg that made the test file); MP3 adds its own.
            let lossy = matches!(o.codec.as_deref(), Some("MP3" | "AAC" | "OGG" | "Opus"));
            let tolerance = if matches!(format, Format::Mp3V0 | Format::Opus | Format::Ogg) || lossy { 120 } else { 30 };
            assert!(
                (c.duration_ms - o.duration_ms).abs() <= tolerance,
                "{name}: {} lasts {} ms, was {} ms",
                o.title,
                c.duration_ms,
                o.duration_ms
            );
            assert_eq!(c.album, o.album, "{name}: album of {}", o.title);
            if format == Format::Opus {
                assert_eq!(c.sample_rate, Some(48_000));
            } else if format == Format::Ogg {
                continue;
            } else if format == Format::Mp3V0 {
                assert!(c.sample_rate.unwrap() <= 48_000);
            } else if o.codec.as_deref() == Some("DSD") {
                assert_eq!(
                    (c.sample_rate, c.bit_depth),
                    (Some(88_200), Some(24)),
                    "DSD becomes 24/88.2"
                );
            } else if !matches!(o.codec.as_deref(), Some("MP3" | "AAC" | "OGG" | "Opus")) {
                assert_eq!(c.sample_rate, o.sample_rate, "{name}: rate of {}", o.title);
                assert_eq!(
                    c.bit_depth,
                    o.bit_depth.map(|b| b.min(24).max(16)),
                    "{name}: depth of {}",
                    o.title
                );
            }
        }
        if format != Format::Wav {
            assert!(
                out.albums("title").unwrap().iter().any(|a| a.has_cover),
                "{name}: artwork came along"
            );
        }
        if format == Format::Flac {
            // Lossless to FLAC at the same bit depth is the same audio, sample for sample.
            let lossless = |o: &&yorify_lib::db::Track| {
                matches!(o.codec.as_deref(), Some("FLAC" | "WAV" | "APE" | "WavPack"))
                    && matches!(o.bit_depth, Some(16 | 24))
            };
            let o = originals.iter().find(lossless).unwrap();
            let c = converted
                .iter()
                .find(|c| c.title == o.title && c.artist == o.artist)
                .unwrap();
            let a: Vec<f32> = AudioFile::open(std::path::Path::new(&o.path))
                .unwrap()
                .collect();
            let b: Vec<f32> = AudioFile::open(std::path::Path::new(&c.path))
                .unwrap()
                .collect();
            assert!(a == b, "lossless");
        }
    }

    // Converting again skips what is already there.
    let again = convert::convert(
        &db,
        &covers,
        &ids,
        Format::Mp3V0,
        &tmp.join("mp3"),
        "{albumartist}/{album}/{track} {title}",
        &convert::Options::default(),
        &AtomicBool::new(false),
        &|_| {},
    )
    .unwrap();
    assert_eq!((again.converted, again.skipped), (0, ids.len()));
    if std::env::var_os("KEEP").is_none() {
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
