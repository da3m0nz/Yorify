//! Library tools on a copy of the test library (YORIFY_TEST_LIB): ratings and
//! filters, renaming files by their tags, duplicates and missing files.

use std::path::{Path, PathBuf};
use yorify_lib::{
    db::{Db, SongFilter},
    organize, scanner,
};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        let dest = to.join(e.file_name());
        if p.is_dir() {
            copy_dir(&p, &dest);
        } else {
            std::fs::copy(&p, &dest).unwrap();
        }
    }
}

#[test]
fn ratings_rename_duplicates_missing() {
    let Some(src) = std::env::var_os("YORIFY_TEST_LIB").map(PathBuf::from) else {
        eprintln!("YORIFY_TEST_LIB not set; skipping");
        return;
    };
    let tmp = std::env::temp_dir().join(format!("yorify-tools-{}", std::process::id()));
    let lib = tmp.join("lib");
    copy_dir(&src, &lib);
    let db = Db::open(&tmp.join("t.db")).unwrap();
    let root = lib.to_string_lossy().to_string();
    db.add_folder(&root).unwrap();
    let covers = tmp.join("covers");
    scanner::scan(&db, std::slice::from_ref(&root), &covers, &|_| {}).unwrap();
    let all = db.track_ids("title", &SongFilter::default()).unwrap();
    let albums_before = db.albums("title").unwrap().len();

    // Ratings and filters.
    db.set_rating(&all[..3], 5).unwrap();
    db.set_rating(&all[3..4], 2).unwrap();
    let top = SongFilter {
        min_rating: 4,
        ..Default::default()
    };
    assert_eq!(db.track_count(&top).unwrap(), 3);
    assert_eq!(db.smart_playlist("top-rated").unwrap().len(), 3);
    let flac = SongFilter {
        format: Some("FLAC".into()),
        ..Default::default()
    };
    let n_flac = db.track_count(&flac).unwrap();
    let formats = db.formats().unwrap();
    assert_eq!(formats.iter().find(|(f, _)| f == "FLAC").unwrap().1, n_flac);
    let by_quality = db
        .tracks_page("quality", &SongFilter::default(), 0, 1)
        .unwrap();
    assert_eq!(
        by_quality[0].codec.as_deref(),
        Some("DSD"),
        "DSD sorts first by quality"
    );

    // Rename every song from its tags.
    let pattern = "{albumartist}/{album}/{disc}-{track} {title}";
    let plan = organize::plan(&db, &all, pattern).unwrap();
    for m in &plan {
        println!("{:>8}  {}  →  {}", m.status, m.from, m.to);
    }
    let moving = plan.iter().filter(|m| m.status == "move").count();
    assert!(moving > 5);
    let rated: Vec<i64> = all[..3].to_vec();
    let r = organize::apply(&db, &covers, &all, pattern).unwrap();
    assert!(r.failed.is_empty(), "{:?}", r.failed);
    assert_eq!(r.moved, moving);
    // Every song is still there, at its new place, with its rating.
    assert_eq!(
        db.track_ids("title", &SongFilter::default()).unwrap().len(),
        all.len()
    );
    for m in plan.iter().filter(|m| m.status == "move") {
        assert!(Path::new(&m.to).is_file(), "{} exists", m.to);
        assert!(!Path::new(&m.from).exists(), "{} moved away", m.from);
    }
    for t in db.tracks_by_ids(&rated).unwrap() {
        assert_eq!(t.rating, 5);
        assert!(Path::new(&t.path).is_file());
    }
    assert_eq!(db.albums("title").unwrap().len(), albums_before);
    // A rescan finds nothing new or gone, and a second plan has nothing to do.
    let s = scanner::scan(&db, std::slice::from_ref(&root), &covers, &|_| {}).unwrap();
    assert_eq!((s.updated, s.removed), (0, 0), "{s:?}");
    assert!(organize::plan(&db, &all, pattern)
        .unwrap()
        .iter()
        .all(|m| m.status != "move"));

    // A copy of a song in another folder is a duplicate; a deleted file is missing.
    let one = db.tracks_by_ids(&all[..1]).unwrap().remove(0);
    let copy_dir_path = lib.join("Copies");
    std::fs::create_dir_all(&copy_dir_path).unwrap();
    let copy = copy_dir_path.join(Path::new(&one.path).file_name().unwrap());
    std::fs::copy(&one.path, &copy).unwrap();
    scanner::scan(&db, std::slice::from_ref(&root), &covers, &|_| {}).unwrap();
    let dups = db.duplicates().unwrap();
    assert!(dups
        .iter()
        .any(|g| g.iter().any(|t| t.path == copy.to_string_lossy())));
    std::fs::remove_file(&copy).unwrap();
    let missing = db.missing().unwrap();
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0].path, copy.to_string_lossy());
    db.remove_tracks(&[missing[0].id]).unwrap();
    assert!(db.missing().unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&tmp);
}
